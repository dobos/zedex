//! Turning text into numbers, and debugger data into text.

use crate::debug::registers::{
    Flag, RegisterKind, find_register, read_register,
};
use crate::debug::symbols::{SourcePlace, Symbols};
use crate::debug::{Debugger, RunTime, StopReason};
use crate::machine::Machine;
use crate::memory::MemoryHandle;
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
    let (name, offset) = match text.split_once('+') {
        Some((name, offset)) => (name, parse_number(debugger, offset)?),
        None => (text, 0),
    };
    let value = match debugger.symbols.find_value(name) {
        Some(value) => u64::try_from(value)
            .map_err(|_| format!("{name} is {value}, not an address"))?,
        None => parse_number(debugger, name)
            .map_err(|_| format!("{name} is neither a number nor a name"))?,
    };
    Ok(value.saturating_add(offset))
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
pub fn parse_memory_address(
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

/// Parse the place of a command such as `break`.
///
/// # Arguments
/// * `debugger` - Debugger that knows registers, names and source lines.
/// * `text` - An address as for `parse_address`, or a source line as for
///   `parse_source_line`.
///
/// # Returns
/// The addresses in ascending order, at least one. A line in a macro has one
/// for each use.
///
/// # Errors
/// Fails if the text is neither an address nor a line with code.
pub fn parse_places(
    debugger: &Debugger,
    text: &str,
) -> Result<Vec<u16>, String> {
    match parse_source_line(text)? {
        Some((file, line)) => {
            let (_, addresses) = debugger.symbols.find_code(file, line)?;
            Ok(addresses)
        }
        None => Ok(vec![parse_address(debugger, text)?]),
    }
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
        _ => Err(format!("{text} needs a line number behind the colon")),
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
/// * `symbols` - All names.
/// * `address` - The address.
///
/// # Returns
/// The number, and a name such as `main+5` behind it if there is one.
pub fn format_address(symbols: &Symbols, address: u16) -> String {
    match symbols.describe_address(address) {
        Some(name) => format!("{address:04X} {name}"),
        None => format!("{address:04X}"),
    }
}

/// Format the source lines that belong to an address, for a sentence.
///
/// # Arguments
/// * `symbols` - All source lines.
/// * `address` - The address.
///
/// # Returns
/// A text such as `, demo.asm:48, used in demo.asm:77`, or an empty one.
pub fn format_source_places(symbols: &Symbols, address: u16) -> String {
    let Some(place) = symbols.find_place(address) else {
        return String::new();
    };
    let mut text = format!(", {}:{}", place.name, place.line);
    for place in symbols.list_macro_uses(address) {
        text += &format!(", used in {}:{}", place.name, place.line);
    }
    text
}

/// Format the source lines that belong to an address.
///
/// # Arguments
/// * `symbols` - All source lines.
/// * `address` - The address.
///
/// # Returns
/// A line with the place and the text of the source, one more for each macro
/// that led there, or an empty text.
pub fn format_source_lines(symbols: &Symbols, address: u16) -> String {
    let format_line = |start: &str, place: &SourcePlace| {
        let text = place.file.get_text(place.line).unwrap_or_default();
        let text = strip_control_characters(text);
        let line = format!("{start}{}:{}  {text}", place.name, place.line);
        format!("{}\n", line.trim_end())
    };
    let Some(place) = symbols.find_place(address) else {
        return String::new();
    };
    let mut text = format_line("", &place);
    for place in symbols.list_macro_uses(address) {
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
/// * `address` - Address whose lines are marked with `>`.
///
/// # Returns
/// The name of the file and its lines with their numbers.
pub fn format_source(
    symbols: &Symbols,
    place: &SourcePlace,
    count: usize,
    address: u16,
) -> String {
    let mut marked_places = symbols.list_macro_uses(address);
    marked_places.extend(symbols.find_place(address));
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
/// * `symbols` - All names.
/// * `instruction` - The instruction.
///
/// # Returns
/// One line of text, or two if the address has a name.
pub fn format_named_instruction(
    symbols: &Symbols,
    instruction: &Disassembly,
) -> String {
    let text = format_instruction(symbols, instruction);
    match symbols.find_name(instruction.address) {
        Some(name) => format!("{name}:\n{text}"),
        None => text,
    }
}

/// Format an instruction with its address and bytes.
///
/// # Arguments
/// * `symbols` - Names for the addresses in the instruction.
/// * `instruction` - The instruction.
///
/// # Returns
/// One line of text.
pub fn format_instruction(
    symbols: &Symbols,
    instruction: &Disassembly,
) -> String {
    let bytes: Vec<String> = instruction
        .bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    format!(
        "{:04X}  {:<12} {}\n",
        instruction.address,
        bytes.join(" "),
        symbols.format_instruction(instruction)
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
