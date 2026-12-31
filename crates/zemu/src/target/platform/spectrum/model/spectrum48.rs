//! The 16K and the 48K Spectrum: the same board with less or more memory.

use zedex::platform::spectrum::rom::LINE_END;

use super::Model;
use crate::device::memory::{MemoryBlock, MemorySizeError};
use crate::machine::Machine;
use crate::target::platform::spectrum::device::ula::{
    MEMORY_ADDRESS, MEMORY_SIZE, Ula,
};

/// Clock rate in T-states per second.
const CLOCK_RATE: u32 = 3_500_000;

/// The Spectrum with 16K of RAM.
///
/// Nothing answers from `8000` to `FFFF`: it reads as `FF`, and what is
/// written there is lost. The original ROM needs no change, because it looks
/// how much memory there is.
pub const SPECTRUM_16: Model = Model {
    program: "spectrum16",
    title: "16K Spectrum",
    clock_rate: CLOCK_RATE,
    builder: |rom, has_ula| build_machine(rom, 0x4000, has_ula),
};

/// The Spectrum with 48K of RAM.
pub const SPECTRUM_48: Model = Model {
    program: "spectrum48",
    title: "48K Spectrum",
    clock_rate: CLOCK_RATE,
    builder: |rom, has_ula| build_machine(rom, 0xC000, has_ula),
};

/// Build a machine with this board.
///
/// # Arguments
/// * `rom` - Contents of the ROM.
/// * `ram_size` - Size of the RAM in bytes, at least that behind the ULA.
/// * `has_ula` - False to leave out the ULA. Its memory is there anyway.
///
/// # Returns
/// The machine, ready to boot.
///
/// # Errors
/// Fails if the ROM has an unsuitable size.
fn build_machine(
    rom: Vec<u8>,
    ram_size: usize,
    has_ula: bool,
) -> Result<Machine, MemorySizeError> {
    let mut machine = Machine::new(CLOCK_RATE);
    machine.set_line_end(LINE_END);
    machine.add_device(MemoryBlock::create_rom("rom", 0x0000, rom)?);
    let (mut address, mut size) = (MEMORY_ADDRESS, ram_size);
    if has_ula {
        machine.add_device(Ula::new());
        address += MEMORY_SIZE as u16;
        size -= MEMORY_SIZE;
    }
    if size > 0 {
        machine.add_device(MemoryBlock::create_ram("ram", address, size)?);
    }
    Ok(machine)
}
