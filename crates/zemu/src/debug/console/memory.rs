//! Commands that show and change memory, also in banks that are hidden.

use super::commands::{
    CommandResult, DEFAULT_LINES, check_count, parse_optional, take_raw_option,
};
use super::session::Session;
use super::symbol_files::load_program_symbols;
use crate::debug::text::{
    format_dump, format_named_instruction, parse_byte, parse_number,
    parse_place,
};
use crate::debug::{Debugger, Place};
use crate::memory::MemoryLayout;

/// Bytes shown by `dump` if no size is given.
const DEFAULT_DUMP_SIZE: u64 = 64;
/// Number of addresses of the CPU.
const ADDRESS_COUNT: usize = 0x10000;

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
pub fn show_instructions(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    let debugger = &*session.debugger;
    let (symbols, arguments) = take_raw_option(&debugger.symbols, arguments);
    check_count(&arguments, 0, 2)?;
    let map = debugger.get_machine().get_memory_map();
    let (mut address, layout) = match arguments.first() {
        Some(text) => parse_place(debugger, text)?
            .build_layout(map)
            .ok_or("the CPU never sees this memory; dump shows it")?,
        None => session.get_frame_place(),
    };
    let count = parse_optional(session, arguments.get(1), DEFAULT_LINES)?;
    let mut view = debugger.build_view(&layout);
    view.symbols = symbols;
    let mut text = String::new();
    for _ in 0..count.min(ADDRESS_COUNT as u64) {
        let instruction = debugger.disassemble_with(&layout, address);
        text += &format_named_instruction(&view, &instruction);
        address = instruction.get_end();
    }
    Ok(text)
}

/// Read bytes for the user.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `place` - Where they begin.
/// * `size` - Their number.
///
/// # Returns
/// The number to show for the first byte, and the bytes. There are fewer at
/// the end of the memory.
fn read_bytes(
    debugger: &Debugger,
    place: Place,
    size: usize,
) -> (usize, Vec<u8>) {
    let machine = debugger.get_machine();
    let map = machine.get_memory_map();
    if let Some((memory, offset)) = place.find_byte(map) {
        let bytes = &map.get_bytes(memory)[offset..];
        let start = match place {
            Place::Visible { address, .. } => usize::from(address),
            _ => offset,
        };
        return (start, bytes[..size.min(bytes.len())].to_vec());
    }
    let start = place.list_addresses(map).first().copied().unwrap_or(0);
    let start = usize::from(start);
    let bytes = (start..ADDRESS_COUNT)
        .take(size)
        .map(|address| machine.peek_memory(address as u16));
    (start, bytes.collect())
}

/// Carry out `dump`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Address and size.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
pub fn dump_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 2)?;
    let size = parse_optional(session, arguments.get(1), DEFAULT_DUMP_SIZE)?;
    let size = size.min(ADDRESS_COUNT as u64) as usize;
    let place = parse_place(session.debugger, arguments[0])?;
    let (start, bytes) = read_bytes(session.debugger, place, size);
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
pub fn peek_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    let place = parse_place(session.debugger, arguments[0])?;
    let (_, bytes) = read_bytes(session.debugger, place, 1);
    let value = bytes.first().ok_or("there is no byte")?;
    let map = session.debugger.get_machine().get_memory_map();
    Ok(format!("{}: {value:02X} (#{value})\n", place.format(map)))
}

/// Change a range of memory.
///
/// # Arguments
/// * `session` - The session.
/// * `place` - Where it begins.
/// * `bytes` - New contents.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the range does not fit or contains unused addresses.
fn change_memory(
    session: &mut Session,
    place: Place,
    bytes: &[u8],
) -> CommandResult {
    let machine = session.debugger.get_machine_mut();
    let map = machine.get_memory_map();
    if let Some((memory, offset)) = place.find_byte(map) {
        let view = map.get_view(memory);
        if offset + bytes.len() > view.bytes.len() {
            let (name, last) = (view.name, view.bytes.len() - 1);
            return Err(format!(
                "the bytes do not fit into {name}, which ends at {last:04X}"
            )
            .into());
        }
        for (index, byte) in bytes.iter().enumerate() {
            machine.change_memory(memory, offset + index, *byte);
        }
        return Ok(format!("{} bytes written (decimal)\n", bytes.len()));
    }
    let start = place.list_addresses(map).first().copied().unwrap_or(0);
    let start = usize::from(start);
    if start + bytes.len() > ADDRESS_COUNT {
        return Err("the bytes do not fit below 10000".into());
    }
    let mut failures = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        if !machine.poke_memory((start + index) as u16, byte) {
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
pub fn poke_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 2, usize::MAX)?;
    let place = parse_place(session.debugger, arguments[0])?;
    let bytes: Result<Vec<u8>, String> = arguments[1..]
        .iter()
        .map(|text| parse_byte(session.debugger, text))
        .collect();
    change_memory(session, place, &bytes?)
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
pub fn fill_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 3, 3)?;
    let place = parse_place(session.debugger, arguments[0])?;
    let size = parse_number(session.debugger, arguments[1])?;
    let byte = parse_byte(session.debugger, arguments[2])?;
    // One more than fits is enough to get the error message.
    let bytes = vec![byte; size.min(ADDRESS_COUNT as u64 + 1) as usize];
    change_memory(session, place, &bytes)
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
/// They belong to the memories that have received the program.
pub fn load_file(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 2, 2)?;
    let place = parse_place(session.debugger, arguments[1])?;
    let files = session.files;
    let file = files.locate(arguments[0]);
    let bytes = files.read(&file)?;
    let text = change_memory(session, place, &bytes)?;
    let map = session.debugger.get_machine().get_memory_map();
    let Some((address, seen)) = place.build_layout(map) else {
        return Ok(text);
    };
    let layout = map.has_banks().then(|| {
        let mut layout = map.build_program_layout();
        copy_program_part(&mut layout, &seen, address, bytes.len());
        layout
    });
    let debugger = &mut *session.debugger;
    let names =
        load_program_symbols(debugger, files, &file, Some(address), layout);
    Ok(text + &names)
}

/// Take over the memories that have received a program.
///
/// # Arguments
/// * `layout` - Receives them.
/// * `seen` - Where the program was stored.
/// * `address` - Its first address.
/// * `size` - Its size.
fn copy_program_part(
    layout: &mut MemoryLayout,
    seen: &MemoryLayout,
    address: u16,
    size: usize,
) {
    let last = usize::from(address) + size.saturating_sub(1);
    let last = last.min(ADDRESS_COUNT - 1) as u16;
    layout.copy_part(seen, address, last);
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
pub fn save_file(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 3, 3)?;
    let place = parse_place(session.debugger, arguments[1])?;
    let size = parse_number(session.debugger, arguments[2])?;
    // One more than there can be is enough to notice it.
    let wanted = size.min(ADDRESS_COUNT as u64 + 1) as usize;
    let (start, bytes) = read_bytes(session.debugger, place, wanted);
    if bytes.len() < wanted {
        let last = (start + bytes.len()).saturating_sub(1);
        return Err(format!("the range goes beyond {last:04X}").into());
    }
    let file = session.files.locate(arguments[0]);
    session.files.write(&file, &bytes)?;
    Ok(format!("{size} bytes saved (decimal)\n"))
}
