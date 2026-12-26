//! What the tape drive has to know about a ROM.
//!
//! Copying the bytes is the same for all ROMs. Only the addresses and the
//! header of a file are different, so each ROM has a small type here.

use emulator::machine::Machine;

/// A header tells what a file on a tape is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Kind of the file in words, such as `Bytes`.
    pub kind: &'static str,
    /// Name without the spaces at its end. Empty if any name will do.
    pub name: String,
    /// Length of the data block that follows.
    pub size: u16,
}

/// A ROM profile knows the tape routines of a ROM.
///
/// Both routines take the kind of block in A, the address in IX and the
/// length in DE. For loading, carry is set to load the block and clear to
/// compare it with the memory.
pub trait RomProfile: Send {
    /// Get the routine that reads a block.
    ///
    /// # Returns
    /// Its address.
    fn get_load_address(&self) -> u16;

    /// Get the routine that writes a block.
    ///
    /// # Returns
    /// Its address.
    fn get_save_address(&self) -> u16;

    /// Get the place where both routines end.
    ///
    /// # Returns
    /// Its address. The ROM restores the border there, switches the
    /// interrupts on and returns, with carry set if all went well.
    fn get_end_address(&self) -> u16;

    /// Check whether this ROM is in the memory.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Returns
    /// True if both routines are there.
    fn is_present(&self, machine: &Machine) -> bool;

    /// Find the file that BASIC is looking for.
    ///
    /// # Arguments
    /// * `machine` - The machine, at the start of the load routine.
    ///
    /// # Returns
    /// Its header without the size, which is 0. Nothing if the block is not
    /// a header that BASIC wants.
    fn find_wanted_header(&self, machine: &Machine) -> Option<Header>;

    /// Read the header that is about to be saved.
    ///
    /// # Arguments
    /// * `machine` - The machine, at the start of the save routine.
    ///
    /// # Returns
    /// The header, or nothing if the block is another one.
    fn read_saved_header(&self, machine: &Machine) -> Option<Header>;
}

/// The original ROM of the 48K Spectrum.
pub struct OriginalRom;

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
/// Length of a header without its kind of block and checksum.
const HEADER_SIZE: u16 = 17;
/// Offset of the name in a header, behind the kind of file.
const NAME_OFFSET: u16 = 1;
/// Length of the name.
const NAME_SIZE: u16 = 10;
/// Offset of the length of the data.
const SIZE_OFFSET: u16 = 11;
/// First character of the name if any file will do.
const ANY_NAME: u8 = 0xFF;
/// Kinds of files, in the order of their numbers and as the ROM shows them.
const FILE_KINDS: [&str; 4] =
    ["Program", "Number array", "Character array", "Bytes"];

impl RomProfile for OriginalRom {
    fn get_load_address(&self) -> u16 {
        LOAD_ADDRESS
    }

    fn get_save_address(&self) -> u16 {
        SAVE_ADDRESS
    }

    fn get_end_address(&self) -> u16 {
        END_ADDRESS
    }

    fn is_present(&self, machine: &Machine) -> bool {
        let has_code = |address, code: &[u8]| {
            machine.copy_memory(address, code.len() as u16) == code
        };
        has_code(LOAD_ADDRESS, &LOAD_CODE) && has_code(SAVE_ADDRESS, &SAVE_CODE)
    }

    fn find_wanted_header(&self, machine: &Machine) -> Option<Header> {
        let registers = &machine.cpu.registers;
        if read_word(machine, registers.sp) != HEADER_RETURN_ADDRESS {
            return None;
        }
        // The wanted header is directly before the one that is loaded.
        let address = registers.ix.wrapping_sub(HEADER_SIZE);
        let header = read_header(machine, address)?;
        Some(Header { size: 0, ..header })
    }

    fn read_saved_header(&self, machine: &Machine) -> Option<Header> {
        let registers = &machine.cpu.registers;
        let size = u16::from_be_bytes([registers.d, registers.e]);
        if registers.a != 0 || size != HEADER_SIZE {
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
    let kind = usize::from(machine.peek_memory(address));
    let kind = *FILE_KINDS.get(kind)?;
    let name_address = address.wrapping_add(NAME_OFFSET);
    let name = machine.copy_memory(name_address, NAME_SIZE);
    let name = if name[0] == ANY_NAME {
        String::new()
    } else {
        name.into_iter().map(translate_character).collect()
    };
    Some(Header {
        kind,
        name: name.trim_end().to_string(),
        size: read_word(machine, address.wrapping_add(SIZE_OFFSET)),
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
