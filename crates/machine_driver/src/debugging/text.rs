//! Turning text into numbers, and debugger data into text.

use emulator::debugger::Debugger;
use emulator::debugger::register_access::read_register;
use emulator::debugger::symbols::Symbols;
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
        let cpu = &debugger.get_machine().cpu;
        read_register(cpu, &name.to_lowercase()).map(u64::from)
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
/// * `machine` - The machine.
///
/// # Returns
/// One line of text.
pub fn format_main_registers(machine: &Machine) -> String {
    let registers = &machine.cpu.registers;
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

/// Format all registers, the flags and the time.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// Several lines of text.
pub fn format_all_registers(machine: &Machine) -> String {
    let registers = &machine.cpu.registers;
    let flags: Vec<&str> = FLAG_NAMES
        .iter()
        .enumerate()
        .filter(|(index, name)| {
            !name.is_empty() && registers.f & (0x80 >> index) != 0
        })
        .map(|(_, name)| *name)
        .collect();
    let interrupts = if registers.iff1 { "on" } else { "off" };
    let halted = if machine.cpu.is_halted {
        ", halted"
    } else {
        ""
    };
    let mut text = format_main_registers(machine);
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
    text += &format!("flags set: {}\n", flags.join(" "));
    text += &format!(
        "interrupts {interrupts}, mode {}{halted}\n",
        registers.interrupt_mode
    );
    let clock = machine.get_clock();
    let seconds = clock as f64 / f64::from(machine.get_clock_rate());
    text += &format!("T-states: {clock} ({seconds:.6} s)\n");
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
