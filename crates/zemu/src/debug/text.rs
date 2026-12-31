//! Turning text into numbers, and debugger data into text.

use crate::debug::places::find_mapping;
use crate::debug::registers::{
    Flag, RegisterKind, find_register, read_register,
};
use crate::debug::symbols::{SourcePlace, Symbols};
use crate::debug::{
    AddressView, Condition, Debugger, Place, RunTime, StopReason,
};
use crate::machine::Machine;
use crate::memory::{Location, MemoryHandle};
use crate::target::{
    Disassembly, REGISTER_LINES, REGISTERS, Registers, TIME_UNIT,
    describe_interrupts,
};

/// Parse a number.
///
/// # Arguments
/// * `debugger` - Debugger whose registers can be named.
/// * `text` - `1F` or `0x1F` in hexadecimal, `#31` in decimal, or `$hl` for
///   the value of a register.
///
/// # Returns
/// The number.
///
/// # Errors
/// Fails if the text has none of these forms.
pub fn parse_number(debugger: &Debugger, text: &str) -> Result<u64, String> {
    let number = if let Some(name) = text.strip_prefix('$') {
        let registers = &debugger.get_machine().cpu.registers;
        read_register(registers, name).map(u64::from)
    } else if let Some(digits) = text.strip_prefix('#') {
        digits.parse().ok()
    } else {
        let digits = text.strip_prefix("0x").unwrap_or(text);
        u64::from_str_radix(digits, 16).ok()
    };
    number.ok_or_else(|| format!("{text} is not a number"))
}

/// Parse a value that can be a name.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers and names.
/// * `text` - A name such as `main`, a name with an offset such as `main+5`,
///   or a number as for `parse_number`.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails if this is neither a name nor a number.
///
/// # Details
/// A name can look like a hexadecimal number, for example `add`. The name is
/// used then, and `0xadd` is the number.
pub fn parse_value(debugger: &Debugger, text: &str) -> Result<u64, String> {
    let (name, offset) = split_offset(debugger, text)?;
    let value = match debugger.symbols.find_value(name) {
        Some(value) => u64::try_from(value)
            .map_err(|_| format!("{name} is {value}, not an address"))?,
        None => parse_number(debugger, name)
            .map_err(|_| format!("{name} is neither a number nor a name"))?,
    };
    Ok(value.saturating_add(offset))
}

/// Split the offset from a name.
///
/// # Arguments
/// * `debugger` - Debugger whose registers can be named.
/// * `text` - A name such as `main` or `main+5`.
///
/// # Returns
/// The name and the offset, which can be 0.
///
/// # Errors
/// Fails if no number follows the `+`.
fn split_offset<'a>(
    debugger: &Debugger,
    text: &'a str,
) -> Result<(&'a str, u64), String> {
    Ok(match text.split_once('+') {
        Some((name, offset)) => (name, parse_number(debugger, offset)?),
        None => (text, 0),
    })
}

/// Parse a 16-bit address.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers and names.
/// * `text` - A name or number as for `parse_value`.
///
/// # Returns
/// The address.
///
/// # Errors
/// Fails if the text is neither a name nor a number, or too large.
pub fn parse_address(debugger: &Debugger, text: &str) -> Result<u16, String> {
    let number = parse_value(debugger, text)?;
    u16::try_from(number).map_err(|_| format!("{text} is above FFFF"))
}

/// Parse an address in a memory, which the CPU does not have to see.
///
/// # Arguments
/// * `debugger` - Debugger that knows the machine.
/// * `text` - Name of the memory and a number, such as `rom0@0556`.
///
/// # Returns
/// The memory and the place in it, or nothing if there is no `@`.
///
/// # Errors
/// Fails if there is no such memory or it is not that large.
fn parse_memory_address(
    debugger: &Debugger,
    text: &str,
) -> Result<Option<(MemoryHandle, usize)>, String> {
    let Some((name, offset)) = text.split_once('@') else {
        return Ok(None);
    };
    let map = debugger.get_machine().get_memory_map();
    let memory = map
        .find_memory(name)
        .ok_or_else(|| format!("there is no memory {name}, see devices"))?;
    let offset = parse_number(debugger, offset)?;
    let size = map.get_bytes(memory).len();
    match usize::try_from(offset) {
        Ok(offset) if offset < size => Ok(Some((memory, offset))),
        _ => Err(format!("{name} ends at {:04X}", size - 1)),
    }
}

/// Parse an address that can say which memory is meant.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers, names and the machine.
/// * `text` - An address as for `parse_address`; `3:C123` for such an address
///   with memory `3` there; or `3@0123` for a byte of this memory.
///
/// # Returns
/// The place. A name means the memory of its program.
///
/// # Errors
/// Fails if the text is something else, or if the memory is never there.
pub fn parse_place(debugger: &Debugger, text: &str) -> Result<Place, String> {
    if let Some((memory, offset)) = parse_memory_address(debugger, text)? {
        return Ok(Place::Stored { memory, offset });
    }
    let Some((name, address)) = text.split_once(':') else {
        let address = parse_address(debugger, text)?;
        let (name, offset) = split_offset(debugger, text)?;
        // The sum is not above FFFF, so the offset is not, either.
        let location = debugger.symbols.locate_name(name, offset as u16);
        return Ok(match location {
            Some(location) => location.into(),
            None => Place::Address(address),
        });
    };
    let map = debugger.get_machine().get_memory_map();
    let memory = map
        .find_memory(name)
        .ok_or_else(|| format!("there is no memory {name}, see devices"))?;
    let address = parse_address(debugger, address)?;
    if find_mapping(map, memory, address).is_none() {
        let mappings = map.list_possible_mappings(memory).into_iter();
        let places: Vec<String> = mappings
            .map(|one| format!("{:04X}-{:04X}", one.first, one.last))
            .collect();
        let places = places.join(" and ");
        return Err(format!(
            "{name} is never at {address:04X}, only at {places}"
        ));
    }
    Ok(Place::Visible { address, memory })
}

/// Check whether a text begins with a memory, not with a source file.
///
/// # Arguments
/// * `debugger` - Debugger that knows the machine.
/// * `text` - A text such as `3:C123` or `demo.asm:84`.
///
/// # Returns
/// True for a memory. A file with the same name needs a directory before it.
pub fn has_memory(debugger: &Debugger, text: &str) -> bool {
    let map = debugger.get_machine().get_memory_map();
    let name = text.split_once([':', '@']).map(|(name, _)| name);
    name.is_some_and(|name| map.find_memory(name).is_some())
}

/// Parse the place of a command such as `break`.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers, names and source lines.
/// * `text` - An address as for `parse_place`, or a source line as for
///   `parse_source_line`.
///
/// # Returns
/// The places in ascending order, at least one. A line in a macro has one
/// for each use.
///
/// # Errors
/// Fails if the text is neither an address nor a line with code.
pub fn parse_places(
    debugger: &Debugger,
    text: &str,
) -> Result<Vec<Place>, String> {
    if !has_memory(debugger, text)
        && let Some((file, line)) = parse_source_line(text)?
    {
        let found = debugger.symbols.find_code(file, line);
        let (_, locations) = found.map_err(|error| {
            // This can also be meant as a memory.
            let has_ending = file.contains('.');
            let hint = if has_ending {
                ""
            } else {
                ", nor is it a memory"
            };
            error + hint
        })?;
        return Ok(locations.into_iter().map(Place::from).collect());
    }
    let map = debugger.get_machine().get_memory_map();
    Ok(vec![parse_place(debugger, text)?.strip_memory(map)])
}

/// Parse the condition of a breakpoint.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers, names and the machine.
/// * `text` - A place such as `3:C000`, if the CPU has to see it, or
///   `3@0123 == 05` for a byte.
///
/// # Returns
/// The condition.
///
/// # Errors
/// Fails if the text is something else.
pub fn parse_condition(
    debugger: &Debugger,
    text: &str,
) -> Result<Condition, String> {
    let (place, value) = match text.split_once("==") {
        Some((place, value)) => {
            (place, Some(parse_byte(debugger, value.trim())?))
        }
        None => (text, None),
    };
    let place = parse_place(debugger, place.trim())?;
    if value.is_none() && matches!(place, Place::Address(_)) {
        return Err(format!(
            "{} is always visible; use 3:C000 for a memory at an address, or \
             C000 == 05 for a byte",
            text.trim()
        ));
    }
    Ok(Condition { place, value })
}

/// Parse a place with a condition, as after `break`.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers, names and the machine.
/// * `place` - A text as for `parse_places`.
/// * `rest` - The words behind it: none, or `if` and a text as for
///   `parse_condition`.
///
/// # Returns
/// The places, at least one, and the condition if there is one.
///
/// # Errors
/// Fails if one of them is something else.
pub fn parse_breakpoint(
    debugger: &Debugger,
    place: &str,
    rest: &[&str],
) -> Result<(Vec<Place>, Option<Condition>), String> {
    let condition = match rest.split_first() {
        None => None,
        Some((&"if", words)) if !words.is_empty() => {
            Some(parse_condition(debugger, &words.join(" "))?)
        }
        Some(_) => {
            return Err("only if and a condition can follow, see help".into());
        }
    };
    Ok((parse_places(debugger, place)?, condition))
}

/// Parse a source line.
///
/// # Arguments
/// * `text` - A file and a line such as `demo.asm:84`. The line is decimal,
///   as in every editor.
///
/// # Returns
/// The file and the line, or nothing if there is no colon.
///
/// # Errors
/// Fails if no number follows the colon.
pub fn parse_source_line(text: &str) -> Result<Option<(&str, usize)>, String> {
    let Some((file, line)) = text.rsplit_once(':') else {
        return Ok(None);
    };
    match line.parse() {
        Ok(line) if line > 0 => Ok(Some((file, line))),
        _ => Err(format!(
            "{text} needs a line number behind the colon, or a memory \
             before it, see devices"
        )),
    }
}

/// Parse a byte.
///
/// # Arguments
/// * `debugger` - Debugger whose registers can be named.
/// * `text` - A number as for `parse_number`.
///
/// # Returns
/// The byte.
///
/// # Errors
/// Fails if the text is not a number or too large.
pub fn parse_byte(debugger: &Debugger, text: &str) -> Result<u8, String> {
    let number = parse_number(debugger, text)?;
    u8::try_from(number).map_err(|_| format!("{text} is above FF"))
}

/// Format an address together with its name.
///
/// # Arguments
/// * `view` - Memories and names.
/// * `address` - The address.
///
/// # Returns
/// The number, and a name such as `main+5` behind it if there is one.
pub fn format_address(view: &AddressView, address: u16) -> String {
    let number = view.format_number(address);
    match view.describe_address(address) {
        Some(name) => format!("{number} {name}"),
        None => number,
    }
}

/// Format the source lines that belong to an address, for a sentence.
///
/// # Arguments
/// * `symbols` - All source lines.
/// * `location` - The address.
///
/// # Returns
/// A text such as `, demo.asm:48, used in demo.asm:77`, or an empty one.
pub fn format_source_places(symbols: &Symbols, location: Location) -> String {
    let Some(place) = symbols.find_place(location) else {
        return String::new();
    };
    let mut text = format!(", {}:{}", place.name, place.line);
    for place in symbols.list_macro_uses(location) {
        text += &format!(", used in {}:{}", place.name, place.line);
    }
    text
}

/// Format the source lines that belong to an address.
///
/// # Arguments
/// * `symbols` - All source lines.
/// * `location` - The address.
///
/// # Returns
/// A line with the place and the text of the source, one more for each macro
/// that led there, or an empty text.
pub fn format_source_lines(symbols: &Symbols, location: Location) -> String {
    let format_line = |start: &str, place: &SourcePlace| {
        let text = place.file.get_text(place.line).unwrap_or_default();
        let text = strip_control_characters(text);
        let line = format!("{start}{}:{}  {text}", place.name, place.line);
        format!("{}\n", line.trim_end())
    };
    let Some(place) = symbols.find_place(location) else {
        return String::new();
    };
    let mut text = format_line("", &place);
    for place in symbols.list_macro_uses(location) {
        text += &format_line("used in ", &place);
    }
    text
}

/// Format a part of a source file.
///
/// # Arguments
/// * `symbols` - All source lines.
/// * `place` - File and first line.
/// * `count` - Number of lines.
/// * `location` - Address whose lines are marked with `>`.
///
/// # Returns
/// The name of the file and its lines with their numbers.
pub fn format_source(
    symbols: &Symbols,
    place: &SourcePlace,
    count: usize,
    location: Location,
) -> String {
    let mut marked_places = symbols.list_macro_uses(location);
    marked_places.extend(symbols.find_place(location));
    let is_marked = |line: usize| {
        marked_places.iter().any(|other| {
            other.line == line && other.file.path == place.file.path
        })
    };
    let mut text = format!("{}\n", place.name);
    let lines = place.file.lines.iter().flatten().enumerate();
    for (index, line) in lines.skip(place.line.saturating_sub(1)).take(count) {
        let number = index + 1;
        let mark = if is_marked(number) { '>' } else { ' ' };
        let line =
            format!("{mark}{number:5}  {}", strip_control_characters(line));
        text += &format!("{}\n", line.trim_end());
    }
    text
}

/// Replace characters that would confuse a terminal.
///
/// # Arguments
/// * `text` - A line of the source.
///
/// # Returns
/// The line with a question mark for each of them.
fn strip_control_characters(text: &str) -> String {
    let is_unsafe =
        |character: char| character.is_control() && character != '\t';
    text.trim_end().replace(is_unsafe, "?")
}

/// Describe why a run has stopped.
///
/// # Arguments
/// * `reason` - Why.
///
/// # Returns
/// One line of text, or nothing if there is no need to tell.
pub fn describe_reason(reason: StopReason) -> &'static str {
    match reason {
        StopReason::Breakpoint => "breakpoint reached\n",
        StopReason::Pause => "paused\n",
        StopReason::Goal | StopReason::Request => "",
    }
}

/// Format the time that a command has taken.
///
/// # Arguments
/// * `time` - The time.
///
/// # Returns
/// One line of text.
pub fn format_run_time(time: RunTime) -> String {
    let interrupts = match time.interrupts {
        0 => String::new(),
        count => format!(", {count} of them in interrupts"),
    };
    format!("+{} {TIME_UNIT}{interrupts}\n", time.total)
}

/// Format an instruction with the name of its address in a line before it.
///
/// # Arguments
/// * `view` - Memories and names.
/// * `instruction` - The instruction.
///
/// # Returns
/// One line of text, or two if the address has a name.
pub fn format_named_instruction(
    view: &AddressView,
    instruction: &Disassembly,
) -> String {
    let text = format_instruction(view, instruction);
    let location = view.locate(instruction.address);
    match view.symbols.find_name(location) {
        Some(name) => format!("{name}:\n{text}"),
        None => text,
    }
}

/// Format an instruction with its address and bytes.
///
/// # Arguments
/// * `view` - Memories, and names for the addresses in the instruction.
/// * `instruction` - The instruction.
///
/// # Returns
/// One line of text.
pub fn format_instruction(
    view: &AddressView,
    instruction: &Disassembly,
) -> String {
    let number = view.format_number(instruction.address);
    format_instruction_at(view, &number, instruction) + "\n"
}

/// Format an instruction with its bytes behind a text of our own.
///
/// # Arguments
/// * `view` - Memories, and names for the addresses in the instruction.
/// * `place` - What to show as its address.
/// * `instruction` - The instruction.
///
/// # Returns
/// The text without a line end.
pub fn format_instruction_at(
    view: &AddressView,
    place: &str,
    instruction: &Disassembly,
) -> String {
    let bytes: Vec<String> = instruction
        .bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    let width = view.get_number_width();
    format!(
        "{place:<width$}  {:<12} {}",
        bytes.join(" "),
        view.symbols
            .format_instruction(instruction, Some(view.layout))
    )
}

/// Format the registers that matter most.
///
/// # Arguments
/// * `registers` - The registers.
///
/// # Returns
/// One line of text.
pub fn format_main_registers(registers: &Registers) -> String {
    format_register_line(registers, REGISTER_LINES[0])
}

/// Format some registers in columns.
///
/// # Arguments
/// * `registers` - The registers.
/// * `names` - Names of those that are wanted.
///
/// # Returns
/// One line of text. Each column has the same width, whether the register is
/// a byte or a word.
fn format_register_line(registers: &Registers, names: &[&str]) -> String {
    let columns: Vec<String> = names
        .iter()
        .filter_map(|name| find_register(name))
        .map(|register| {
            let digits = if register.get_maximum() > 0xFF { 4 } else { 2 };
            let value = format!("{:0digits$X}", register.read(registers));
            format!("{:<3}{value:<4}", register.name.to_uppercase())
        })
        .collect();
    columns.join("  ").trim_end().to_string() + "\n"
}

/// Format the flags that are set.
///
/// # Arguments
/// * `flags` - All flags of a register.
/// * `value` - Value of the register.
///
/// # Returns
/// Their names with spaces between them.
pub fn format_flags(flags: &[Flag], value: u16) -> String {
    let set = flags.iter().filter(|flag| flag.is_set(value));
    let names: Vec<&str> = set.map(|flag| flag.name).collect();
    names.join(" ")
}

/// Format all registers, the flags and the time.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// Several lines of text.
pub fn format_machine_registers(machine: &Machine) -> String {
    let halted = if machine.cpu.is_halted {
        "the CPU is halted\n"
    } else {
        ""
    };
    let clock = machine.get_clock();
    let seconds = clock as f64 / f64::from(machine.get_clock_rate());
    format!(
        "{}{halted}{TIME_UNIT}: {clock} ({seconds:.6} s)\n",
        format_all_registers(&machine.cpu.registers)
    )
}

/// Format all registers and the flags.
///
/// # Arguments
/// * `registers` - The registers.
///
/// # Returns
/// Several lines of text.
pub fn format_all_registers(registers: &Registers) -> String {
    let lines = REGISTER_LINES.iter();
    let mut text: String = lines
        .map(|names| format_register_line(registers, names))
        .collect();
    for register in &REGISTERS {
        if let RegisterKind::Flags(flags) = register.kind {
            let names = format_flags(flags, register.read(registers));
            text += &format!("flags set: {names}\n");
        }
    }
    text + &describe_interrupts(registers) + "\n"
}

/// Format bytes as hexadecimal numbers and as characters.
///
/// # Arguments
/// * `start` - Address of the first byte.
/// * `bytes` - The bytes.
///
/// # Returns
/// One line of text for every 16 bytes.
pub fn format_dump(start: usize, bytes: &[u8]) -> String {
    let mut text = String::new();
    for (index, line) in bytes.chunks(16).enumerate() {
        let numbers: Vec<String> =
            line.iter().map(|byte| format!("{byte:02X}")).collect();
        let characters: String = line
            .iter()
            .map(|&byte| match byte {
                0x20..=0x7E => char::from(byte),
                _ => '.',
            })
            .collect();
        let address = start + index * 16;
        let numbers = numbers.join(" ");
        text += &format!("{address:04X}  {numbers:<47}  {characters}\n");
    }
    text
}

#[cfg(test)]
#[path = "../../tests/unit/debug/test_text.rs"]
mod tests;
