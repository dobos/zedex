//! The 16K and the 48K Spectrum: the same board with less or more memory.

use zedex::platform::spectrum::rom::LINE_END;

use super::{Model, Setup};
use crate::machine::Machine;
use crate::memory::{Memory, MemorySizeError};
use crate::target::platform::spectrum::device::ula::{TIMING_48, Ula};

/// Clock rate in T-states per second.
const CLOCK_RATE: u32 = 3_500_000;
/// Size of the lower RAM, which begins with the screen.
const LOWER_SIZE: usize = 0x4000;

/// Name of a ROM from a cartridge.
const CARTRIDGE_NAME: &str = "cart";

/// The Spectrum with 16K of RAM.
///
/// Nothing answers from `8000` to `FFFF`: it reads as `FF`, and what is
/// written there is lost. The original ROM needs no change, because it looks
/// how much memory there is.
pub const SPECTRUM_16: Model = Model {
    program: "spectrum16",
    title: "16K Spectrum",
    clock_rate: CLOCK_RATE,
    frame_length: TIMING_48.frame_length,
    rom_count: 1,
    has_extensions: true,
    builder: |rom, setup| build_machine(rom, 0, setup),
};

/// The Spectrum with 48K of RAM.
pub const SPECTRUM_48: Model = Model {
    program: "spectrum48",
    title: "48K Spectrum",
    clock_rate: CLOCK_RATE,
    frame_length: TIMING_48.frame_length,
    rom_count: 1,
    has_extensions: true,
    builder: |rom, setup| build_machine(rom, 0x8000, setup),
};

/// Build a machine with this board.
///
/// # Arguments
/// * `rom` - Contents of the ROM.
/// * `upper_size` - Size of the RAM from `8000` in bytes, 0 for none.
/// * `setup` - The parts of the hardware.
///
/// # Returns
/// The machine, ready to boot.
///
/// # Errors
/// Fails if the ROM has an unsuitable size.
///
/// # Details
/// The RAM is made of two sets of chips. The ULA uses only the lower one, so
/// the CPU never waits for the upper one.
fn build_machine(
    rom: Vec<u8>,
    upper_size: usize,
    setup: Setup,
) -> Result<Machine, MemorySizeError> {
    let mut machine = Machine::new(CLOCK_RATE);
    machine.set_line_end(LINE_END);
    let name = if setup.has_cartridge {
        CARTRIDGE_NAME
    } else {
        "rom0"
    };
    machine.add_memory_at(0x0000, Memory::create_rom(name, rom))?;
    let has_contention = setup.has_ula && setup.has_contention;
    let lower =
        Memory::create_ram("low", LOWER_SIZE).set_contended(has_contention);
    let screen = machine.add_memory_at(0x4000, lower)?;
    if upper_size > 0 {
        let upper = Memory::create_ram("high", upper_size);
        machine.add_memory_at(0x8000, upper)?;
    }
    if setup.has_ula {
        machine.add_device(Ula::new(screen, TIMING_48, has_contention));
    }
    Ok(machine)
}
