//! Turning text into numbers, and debugger data into text.

use emulator::cpu::Registers;
use emulator::debugger::register_access::read_register;
use emulator::debugger::symbols::{SourcePlace, Symbols};
use emulator::debugger::{Debugger, RunTime, StopReason};
use emulator::disassembler::Disassembly;
use emulator::machine::Machine;

/// Names of the flags from bit 7 to bit 0. Bits 5 and 3 have none.
const FLAG_NAMES: [&str; 8] = ["S", "Z", "", "H", "", "P", "N", "C"];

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
        read_register(registers, &name.to_lowercase()).map(u64::from)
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

/// Find the bit of a flag.
///
/// # Arguments
/// * `name` - Its name as in `list_flags`.
///
/// # Returns
/// F with only this bit set, or nothing if there is no such flag.
pub fn find_flag_bit(name: &str) -> Option<u8> {
    let index = FLAG_NAMES.iter().position(|flag| *flag == name)?;
    (!name.is_empty()).then_some(0x80 >> index)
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
    format!("+{} T-states{interrupts}\n", time.total)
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
    format!(
        "AF {:04X}  BC {:04X}  DE {:04X}  HL {:04X}  IX {:04X}  IY {:04X}  \
         SP {:04X}\n",
        registers.get_af(),
        registers.get_bc(),
        registers.get_de(),
        registers.get_hl(),
        registers.ix,
        registers.iy,
        registers.sp
    )
}

/// List the flags.
///
/// # Arguments
/// * `value` - The register F.
///
/// # Returns
/// The name of each flag, and whether it is set.
pub fn list_flags(value: u8) -> Vec<(&'static str, bool)> {
    let is_set = |index: usize| value & (0x80_u8 >> index) != 0;
    let flags = FLAG_NAMES.iter().enumerate();
    flags
        .filter(|(_, name)| !name.is_empty())
        .map(|(index, name)| (*name, is_set(index)))
        .collect()
}

/// Format the flags that are set.
///
/// # Arguments
/// * `value` - The register F.
///
/// # Returns
/// Their names with spaces between them.
pub fn format_flags(value: u8) -> String {
    let flags = list_flags(value).into_iter();
    let names: Vec<&str> = flags
        .filter(|(_, is_set)| *is_set)
        .map(|(name, _)| name)
        .collect();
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
        "{}{halted}T-states: {clock} ({seconds:.6} s)\n",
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
    let interrupts = if registers.iff1 { "on" } else { "off" };
    let mut text = format_main_registers(registers);
    text += &format!(
        "AF'{:04X}  BC'{:04X}  DE'{:04X}  HL'{:04X}  I  {:02X}    \
         R  {:02X}    PC {:04X}\n",
        registers.alternate_af,
        registers.alternate_bc,
        registers.alternate_de,
        registers.alternate_hl,
        registers.i,
        registers.r,
        registers.pc
    );
    text += &format!("flags set: {}\n", format_flags(registers.f));
    text += &format!(
        "interrupts {interrupts}, mode {}\n",
        registers.interrupt_mode
    );
    text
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
