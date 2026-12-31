//! The hardware of the 48K Spectrum.

use zedex::platform::spectrum::rom::LINE_END;

use crate::device::memory::{MemoryBlock, MemorySizeError};
use crate::machine::Machine;
use crate::target::platform::spectrum::device::ula::Ula;

/// Clock rate in T-states per second.
pub const CLOCK_RATE: u32 = 3_500_000;
/// Size of the ROM in bytes.
pub const ROM_SIZE: usize = 0x4000;

/// Build the machine.
///
/// # Arguments
/// * `rom` - Contents of the ROM.
///
/// # Returns
/// The machine, ready to boot.
///
/// # Errors
/// Fails if the ROM has an unsuitable size.
pub fn build_machine(rom: Vec<u8>) -> Result<Machine, MemorySizeError> {
    let mut machine = Machine::new(CLOCK_RATE);
    machine.set_line_end(LINE_END);
    machine.add_device(MemoryBlock::create_rom("rom", 0x0000, rom)?);
    machine.add_device(Ula::new());
    machine.add_device(MemoryBlock::create_ram("ram", 0x8000, 0x8000)?);
    Ok(machine)
}

/// Build the machine without its ULA.
///
/// # Arguments
/// * `rom` - Contents of the ROM.
///
/// # Returns
/// The machine. It has all its memory, but no interrupts, keys or picture.
///
/// # Errors
/// Fails if the ROM has an unsuitable size.
pub fn build_machine_without_ula(
    rom: Vec<u8>,
) -> Result<Machine, MemorySizeError> {
    let mut machine = Machine::new(CLOCK_RATE);
    machine.set_line_end(LINE_END);
    machine.add_device(MemoryBlock::create_rom("rom", 0x0000, rom)?);
    machine.add_device(MemoryBlock::create_ram("ram", 0x4000, 0xC000)?);
    Ok(machine)
}
