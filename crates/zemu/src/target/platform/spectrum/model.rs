//! The models of the Spectrum. Those with the same board share a file.

pub mod spectrum128;
pub mod spectrum48;
pub mod spectrum_plus3;

use crate::machine::Machine;
use crate::memory::MemorySizeError;

/// A setup tells which parts of the hardware work.
///
/// By default all do, as on the real machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// False to leave out the ULA: no interrupts, keys or picture. Its memory
    /// is there anyway.
    pub has_ula: bool,
    /// False if the ULA never makes the CPU wait. Then the same code always
    /// takes the same time.
    pub has_contention: bool,
    /// True if the ROM comes from a cartridge, which hides the built-in one.
    /// The only difference is its name.
    pub has_cartridge: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            has_ula: true,
            has_contention: true,
            has_cartridge: false,
        }
    }
}

/// A model is one of the Spectrums that can be emulated.
pub struct Model {
    /// Name of its program.
    pub program: &'static str,
    /// Its name in the help, such as `48K Spectrum`.
    pub title: &'static str,
    /// Clock rate in T-states per second.
    pub clock_rate: u32,
    /// T-states from one frame to the next.
    pub frame_length: u64,
    /// Number of its ROMs, each of 16K.
    pub rom_count: usize,
    /// True if an Interface 1 or a cartridge can be plugged in.
    pub has_extensions: bool,
    /// Builds the machine from the contents of all ROMs.
    builder: fn(Vec<u8>, Setup) -> Result<Machine, MemorySizeError>,
}

impl Model {
    /// Build the machine with all its hardware.
    ///
    /// # Arguments
    /// * `rom` - Contents of the ROM; of several, one behind the other.
    ///
    /// # Returns
    /// The machine, ready to boot.
    ///
    /// # Errors
    /// Fails if the ROM has an unsuitable size.
    pub fn build_machine(
        &self,
        rom: Vec<u8>,
    ) -> Result<Machine, MemorySizeError> {
        (self.builder)(rom, Setup::default())
    }

    /// Build the machine, but only with certain parts.
    ///
    /// # Arguments
    /// * `rom` - Contents of the ROM; of several, one behind the other.
    /// * `setup` - The parts.
    ///
    /// # Returns
    /// The machine, ready to boot.
    ///
    /// # Errors
    /// Fails if the ROM has an unsuitable size.
    pub fn build_machine_with(
        &self,
        rom: Vec<u8>,
        setup: Setup,
    ) -> Result<Machine, MemorySizeError> {
        (self.builder)(rom, setup)
    }
}
