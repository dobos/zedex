//! What the values on the stack mean.

use super::text::{format_address, format_source_places};
use crate::debug::Debugger;
use crate::debug::registers::read_register;
use crate::debug::symbols::Symbols;
use crate::target::STACK_POINTERS;

/// Values below this one are not shown as names, because they are rarely
/// addresses.
const LOWEST_NAMED_VALUE: u16 = 0x100;

/// A stack entry is a value on the stack.
pub struct StackEntry {
    /// Number of the frame that has left it there.
    pub frame: usize,
    pub address: u16,
    /// The value. A single byte is in the lower half.
    pub value: u16,
    /// True if it is only one byte.
    pub is_single: bool,
    /// True for the return address of the frame, which is its last value.
    pub is_return: bool,
    /// What is known about the value, and which registers point to it.
    pub notes: Vec<String>,
}

/// List the values on the stack.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `symbols` - Names for the values, or empty ones.
/// * `frame` - Number of the frame with which to start.
/// * `count` - Number of values.
///
/// # Returns
/// The values from the top of the stack in this frame. There are fewer at
/// the end of the memory, and none if there is no such frame.
///
/// # Details
/// Return addresses are known from the recorded calls. If the number of bytes
/// before one is odd, the first byte stands alone, because routines make room
/// for single bytes at the top.
pub fn list_stack(
    debugger: &Debugger,
    symbols: &Symbols,
    frame: usize,
    count: u64,
) -> Vec<StackEntry> {
    let machine = debugger.get_machine();
    let registers = &machine.cpu.registers;
    let read_pointer = |name| Some((name, read_register(registers, name)?));
    let pointers: Vec<(&str, u16)> = STACK_POINTERS
        .into_iter()
        .filter_map(read_pointer)
        .collect();
    let frames = debugger.list_frames();
    let mut number = frame;
    let mut entries = Vec::new();
    let Some(first) = frames.get(number) else {
        return entries;
    };
    let mut address = u32::from(first.stack_start);
    for _ in 0..count {
        let Ok(place) = u16::try_from(address) else {
            break;
        };
        let call = frames[number].entry.as_ref();
        let slot = call.map(|call| u32::from(call.stack_address));
        let is_single = place == u16::MAX
            || slot
                .is_some_and(|slot| slot > address && slot % 2 != address % 2);
        let low = machine.peek_memory(place);
        let high = match is_single {
            true => 0,
            false => machine.peek_memory(place.wrapping_add(1)),
        };
        let value = u16::from_le_bytes([low, high]);
        let mut notes = Vec::new();
        let is_return = slot == Some(address);
        if is_return {
            let kind = match call {
                Some(call) if call.is_interrupt => "returns from interrupt",
                _ => "returns",
            };
            let layout = call.map_or(first.layout, |call| call.layout);
            let mut view = debugger.get_earlier_view(layout);
            view.symbols = symbols;
            let target = format_address(&view, value);
            let source = format_source_places(symbols, view.locate(value));
            let change = match call {
                Some(call) if call.return_address != value => {
                    format!(", changed from {:04X}", call.return_address)
                }
                _ => String::new(),
            };
            notes.push(format!("{kind} to {target}{source}{change}"));
        } else if !is_single
            && value >= LOWEST_NAMED_VALUE
            && let Some(name) = symbols.find_name(debugger.locate(value))
        {
            notes.push(name.to_string());
        }
        let size = if is_single { 1 } else { 2 };
        for &(name, pointer) in &pointers {
            let offset = u32::from(pointer).checked_sub(address);
            match offset.filter(|offset| *offset < size) {
                Some(0) => notes.push(format!("<- {name}")),
                Some(_) => notes.push(format!("<- {name} at the high byte")),
                None => {}
            }
        }
        entries.push(StackEntry {
            frame: number,
            address: place,
            value,
            is_single,
            is_return,
            notes,
        });
        address += size;
        if is_return {
            number += 1;
        }
    }
    entries
}
