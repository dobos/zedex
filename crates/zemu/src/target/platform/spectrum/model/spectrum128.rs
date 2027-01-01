//! The 128K Spectrum and the +2: the same board with another ROM.
//!
//! The board of the +3 is built here, too, because it differs in few points.

use zedex::platform::spectrum::rom::LINE_END;

use super::{Model, Setup};
use crate::machine::Machine;
use crate::memory::{Memory, MemorySizeError};
use crate::target::platform::spectrum::device::paging::{
    BANK_COUNT, Paging, SCREEN_BANK,
};
use crate::target::platform::spectrum::device::ula::{ULA_128, Ula, UlaModel};
use crate::target::platform::spectrum::rom::ROM_SIZE;

/// Clock rate in T-states per second.
pub(super) const CLOCK_RATE: u32 = 3_546_900;
/// Size of a bank of RAM in bytes.
const BANK_SIZE: usize = 0x4000;

/// The board of the 128 and +2.
const BOARD: Board = Board {
    rom_count: 2,
    // The ULA uses the chips with the odd numbers.
    is_bank_contended: |number| number % 2 == 1,
    ula: ULA_128,
};

/// A board holds what differs between the models with 128K of RAM.
pub(super) struct Board {
    /// Number of ROMs. The last one has the BASIC of the 48K.
    pub rom_count: usize,
    /// Tells whether a bank is shared with the ULA.
    pub is_bank_contended: fn(usize) -> bool,
    /// Its ULA.
    pub ula: UlaModel,
}

/// The Spectrum with 128K of RAM.
pub const SPECTRUM_128: Model = Model {
    program: "spectrum128",
    title: "128K Spectrum",
    clock_rate: CLOCK_RATE,
    frame_length: ULA_128.frame_length,
    rom_count: BOARD.rom_count,
    has_extensions: false,
    builder: |rom, setup| build_board(&BOARD, rom, setup),
};

/// The Spectrum +2 with its own tape recorder, in a gray case.
pub const SPECTRUM_PLUS2: Model = Model {
    program: "spectrum_plus2",
    title: "Spectrum +2",
    ..SPECTRUM_128
};

/// Build a machine with 128K of RAM.
///
/// # Arguments
/// * `board` - The board.
/// * `rom` - Contents of its ROMs, one behind the other.
/// * `setup` - The parts of the hardware.
///
/// # Returns
/// The machine, ready to boot.
///
/// # Errors
/// Fails if the ROMs have an unsuitable size.
pub(super) fn build_board(
    board: &Board,
    rom: Vec<u8>,
    setup: Setup,
) -> Result<Machine, MemorySizeError> {
    if rom.len() != board.rom_count * ROM_SIZE {
        return Err(MemorySizeError { size: rom.len() });
    }
    let mut machine = Machine::new(CLOCK_RATE);
    machine.set_line_end(LINE_END);
    let mut roms = Vec::new();
    for (number, bytes) in rom.chunks(ROM_SIZE).enumerate() {
        let name = format!("rom{number}");
        let rom = Memory::create_rom(&name, bytes.to_vec());
        roms.push(machine.add_memory(rom)?);
    }
    let has_contention = setup.has_ula && setup.has_contention;
    let mut banks = Vec::new();
    for number in 0..BANK_COUNT {
        let is_contended = has_contention && (board.is_bank_contended)(number);
        let bank = Memory::create_ram(&number.to_string(), BANK_SIZE)
            .set_contended(is_contended);
        banks.push(machine.add_memory(bank)?);
    }
    let screen = banks[SCREEN_BANK];
    let banks = std::array::from_fn(|number| banks[number]);
    let paging = Paging::new(roms, banks);
    // BASIC starts programs with its own ROM and bank 0.
    machine.set_program_mappings(paging.build_mappings(board.rom_count - 1, 0));
    machine.add_device(paging);
    if setup.has_ula {
        machine.add_device(Ula::new(screen, board.ula, has_contention));
    }
    Ok(machine)
}
