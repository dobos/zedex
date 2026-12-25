//! The hardware of the 48K Spectrum.

use emulator::devices::{MemoryBlock, MemorySizeError};
use emulator::machine::Machine;

/// Clock rate in T-states per second.
pub const CLOCK_RATE: u32 = 3_500_000;
/// Size of the ROM in bytes.
pub const ROM_SIZE: usize = 0x4000;
/// Address of the first byte of RAM.
const RAM_ADDRESS: u16 = 0x4000;
/// Size of the RAM in bytes.
const RAM_SIZE: usize = 0xC000;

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
    machine.add_device(MemoryBlock::create_rom("rom", 0x0000, rom)?);
    let ram = MemoryBlock::create_ram("ram", RAM_ADDRESS, RAM_SIZE)?;
    machine.add_device(ram);
    Ok(machine)
}
