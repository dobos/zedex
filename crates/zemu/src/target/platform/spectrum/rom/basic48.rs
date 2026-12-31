//! The original ROM of the 48K Spectrum: its tape routines and its BASIC.
//!
//! It is named after its BASIC, because larger models have it as one of their
//! ROMs.

pub mod basic;
pub mod keywords;

use zedex::platform::spectrum::tape::{
    self, FileKind, HEADER_KIND, HEADER_SIZE,
};

use crate::machine::Machine;
use crate::target::platform::spectrum::device::tape::profile::{
    Header, RomProfile,
};

/// The original ROM of the 48K Spectrum.
pub struct Basic48;

/// Address of `LD_BYTES`.
const LOAD_ADDRESS: u16 = 0x0556;
/// Start of this routine.
const LOAD_CODE: [u8; 8] = [0x14, 0x08, 0x15, 0xF3, 0x3E, 0x0F, 0xD3, 0xFE];
/// Address of `SA_BYTES`.
const SAVE_ADDRESS: u16 = 0x04C2;
/// Start of this routine.
const SAVE_CODE: [u8; 8] = [0x21, 0x3F, 0x05, 0xE5, 0x21, 0x80, 0x1F, 0xCB];
/// Address of `SA_LD_RET`.
const END_ADDRESS: u16 = 0x053F;
/// Address behind the call with which BASIC loads a header.
const HEADER_RETURN_ADDRESS: u16 = 0x0771;
/// First character of the name if any file will do.
const ANY_NAME: u8 = 0xFF;
impl RomProfile for Basic48 {
    fn get_load_address(&self) -> u16 {
        LOAD_ADDRESS
    }

    fn get_save_address(&self) -> u16 {
        SAVE_ADDRESS
    }

    fn get_end_address(&self) -> u16 {
        END_ADDRESS
    }

    fn is_matching(&self, rom: &[u8]) -> bool {
        let has_code = |address: u16, code: &[u8]| {
            let start = usize::from(address);
            rom.get(start..start + code.len()) == Some(code)
        };
        has_code(LOAD_ADDRESS, &LOAD_CODE) && has_code(SAVE_ADDRESS, &SAVE_CODE)
    }

    fn find_wanted_header(&self, machine: &Machine) -> Option<Header> {
        let registers = &machine.cpu.registers;
        if read_word(machine, registers.sp) != HEADER_RETURN_ADDRESS {
            return None;
        }
        // The wanted header is directly before the one that is loaded.
        let address = registers.ix.wrapping_sub(HEADER_SIZE as u16);
        let header = read_header(machine, address)?;
        Some(Header { size: 0, ..header })
    }

    fn read_saved_header(&self, machine: &Machine) -> Option<Header> {
        let registers = &machine.cpu.registers;
        let size = u16::from_be_bytes([registers.d, registers.e]);
        if registers.a != HEADER_KIND || usize::from(size) != HEADER_SIZE {
            return None;
        }
        read_header(machine, registers.ix)
    }
}

/// Read a header of the original ROM.
///
/// # Arguments
/// * `machine` - The machine.
/// * `address` - Address of the header.
///
/// # Returns
/// The header, or nothing if there is no such kind of file.
fn read_header(machine: &Machine, address: u16) -> Option<Header> {
    let bytes = machine.copy_memory(address, HEADER_SIZE as u16);
    let header = tape::Header::from_bytes(bytes.first_chunk()?)?;
    let name = if header.name[0] == ANY_NAME {
        String::new()
    } else {
        header.name.into_iter().map(translate_character).collect()
    };
    Some(Header {
        // As the ROM shows it.
        kind: match header.kind {
            FileKind::Program => "Program",
            FileKind::NumberArray => "Number array",
            FileKind::CharacterArray => "Character array",
            FileKind::Code => "Bytes",
        },
        name: name.trim_end().to_string(),
        size: header.size,
    })
}

/// Translate a character of the Spectrum.
///
/// # Arguments
/// * `code` - Its code.
///
/// # Returns
/// The character, or `?` for keywords, graphics and control codes.
fn translate_character(code: u8) -> char {
    match code {
        0x60 => '£',
        0x7F => '©',
        b' '..=b'~' => char::from(code),
        _ => '?',
    }
}

/// Read two bytes of memory.
///
/// # Arguments
/// * `machine` - The machine.
/// * `address` - Address of the low byte.
///
/// # Returns
/// The word.
fn read_word(machine: &Machine, address: u16) -> u16 {
    let bytes = [address, address.wrapping_add(1)];
    u16::from_le_bytes(bytes.map(|address| machine.peek_memory(address)))
}

#[cfg(test)]
#[path = "../../../../../tests/unit/target/platform/spectrum/rom/test_basic48.rs"]
mod tests;
