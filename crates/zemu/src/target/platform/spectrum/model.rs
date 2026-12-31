//! The models of the Spectrum. Those with the same board share a file.

pub mod spectrum48;

use crate::device::memory::MemorySizeError;
use crate::machine::Machine;

/// A model is one of the Spectrums that can be emulated.
pub struct Model {
    /// Name of its program.
    pub program: &'static str,
    /// Its name in the help, such as `48K Spectrum`.
    pub title: &'static str,
    /// Clock rate in T-states per second.
    pub clock_rate: u32,
    /// Builds the machine from the contents of the ROM, with the ULA if the
    /// second argument is true.
    builder: fn(Vec<u8>, bool) -> Result<Machine, MemorySizeError>,
}

impl Model {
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
    pub fn build_machine(
        &self,
        rom: Vec<u8>,
    ) -> Result<Machine, MemorySizeError> {
        (self.builder)(rom, true)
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
        &self,
        rom: Vec<u8>,
    ) -> Result<Machine, MemorySizeError> {
        (self.builder)(rom, false)
    }
}
