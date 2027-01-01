//! The 128K Spectrum and the +2: the same board with another ROM.

use zedex::platform::spectrum::rom::LINE_END;

use super::{Model, Setup};
use crate::machine::Machine;
use crate::memory::{Memory, MemoryHandle, MemorySizeError};
use crate::target::platform::spectrum::device::paging::{
    BANK_COUNT, Paging, ROM_COUNT, SCREEN_BANK,
};
use crate::target::platform::spectrum::device::ula::{TIMING_128, Ula};
use crate::target::platform::spectrum::rom::ROM_SIZE;

/// Clock rate in T-states per second.
const CLOCK_RATE: u32 = 3_546_900;
/// Number of the ROM with the BASIC of the 48K.
const BASIC_ROM: usize = 1;
/// Size of a bank of RAM in bytes.
const BANK_SIZE: usize = 0x4000;

/// The Spectrum with 128K of RAM.
pub const SPECTRUM_128: Model = Model {
    program: "spectrum128",
    title: "128K Spectrum",
    clock_rate: CLOCK_RATE,
    frame_length: TIMING_128.frame_length,
    rom_count: ROM_COUNT,
    has_extensions: false,
    builder: build_machine,
};

/// The Spectrum +2 with its own tape recorder, in a gray case.
pub const SPECTRUM_PLUS2: Model = Model {
    program: "spectrum_plus2",
    title: "Spectrum +2",
    ..SPECTRUM_128
};

/// Build a machine with this board.
///
/// # Arguments
/// * `rom` - Contents of both ROMs, one behind the other.
/// * `setup` - The parts of the hardware.
///
/// # Returns
/// The machine, ready to boot.
///
/// # Errors
/// Fails if the ROMs have an unsuitable size.
fn build_machine(
    rom: Vec<u8>,
    setup: Setup,
) -> Result<Machine, MemorySizeError> {
    if rom.len() != ROM_COUNT * ROM_SIZE {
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
        // The ULA uses the chips with the odd numbers.
        let is_contended = has_contention && number % 2 == 1;
        let bank = Memory::create_ram(&number.to_string(), BANK_SIZE)
            .set_contended(is_contended);
        banks.push(machine.add_memory(bank)?);
    }
    let screen = banks[SCREEN_BANK];
    let paging = Paging::new(
        to_array::<ROM_COUNT>(&roms),
        to_array::<BANK_COUNT>(&banks),
    );
    // BASIC starts programs with its own ROM and bank 0.
    machine.set_program_mappings(paging.build_mappings(BASIC_ROM, 0));
    machine.add_device(paging);
    if setup.has_ula {
        machine.add_device(Ula::new(screen, TIMING_128, has_contention));
    }
    Ok(machine)
}

/// Copy handles into an array.
///
/// # Arguments
/// * `handles` - As many handles as the array has.
///
/// # Returns
/// The array.
fn to_array<const COUNT: usize>(
    handles: &[MemoryHandle],
) -> [MemoryHandle; COUNT] {
    std::array::from_fn(|index| handles[index])
}
