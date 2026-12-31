//! The paging of the 128 and +2: which ROM and which bank the CPU sees.
//!
//! It has no memory. It only stores the last byte written to its port and
//! derives everything from it. The facts are from the FAQ of
//! comp.sys.sinclair, see `docs/agent/plan/memory_banks.md`.

use crate::device::{Device, DeviceRegister, Effect, PortRange};
use crate::memory::{Mapping, MemoryHandle};

/// Number of ROMs.
pub const ROM_COUNT: usize = 2;
/// Number of banks of RAM.
pub const BANK_COUNT: usize = 8;
/// The bank at `4000`. It begins with the normal screen.
pub const SCREEN_BANK: usize = 5;
/// The bank that begins with the second screen.
const SECOND_SCREEN_BANK: usize = 7;
/// The bank at `8000`.
const MIDDLE_BANK: usize = 2;

/// Address lines that the port looks at, A15 and A1. Both have to be 0.
const PORT_MASK: u16 = 0x8002;
/// The port that programs use.
const USUAL_PORT: u16 = 0x7FFD;

/// Bits of the port with the bank at `C000`.
const BANK_BITS: u8 = 0x07;
/// Bit of the port that shows the second screen.
const SCREEN_BIT: u8 = 0x08;
/// Bit of the port that selects the ROM.
const ROM_BIT: u8 = 0x10;
/// Bit of the port that locks it until the next reset.
const LOCK_BIT: u8 = 0x20;

/// A paging selects the memories that the CPU and the ULA use.
pub struct Paging {
    roms: [MemoryHandle; ROM_COUNT],
    banks: [MemoryHandle; BANK_COUNT],
    /// Last value written to the port before it was locked.
    output: u8,
}

impl Paging {
    /// Create the paging. ROM 0 and bank 0 are visible.
    ///
    /// # Arguments
    /// * `roms` - The ROMs, each of 16K.
    /// * `banks` - The banks of RAM, each of 16K.
    ///
    /// # Returns
    /// The new paging.
    pub fn new(
        roms: [MemoryHandle; ROM_COUNT],
        banks: [MemoryHandle; BANK_COUNT],
    ) -> Self {
        Self {
            roms,
            banks,
            output: 0,
        }
    }

    /// List what is visible with a certain choice.
    ///
    /// # Arguments
    /// * `rom` - Number of the ROM.
    /// * `bank` - Number of the bank at `C000`.
    ///
    /// # Returns
    /// The mappings of all four windows.
    pub fn build_mappings(&self, rom: usize, bank: usize) -> Vec<Mapping> {
        let windows = [
            (0x0000, self.roms[rom]),
            (0x4000, self.banks[SCREEN_BANK]),
            (0x8000, self.banks[MIDDLE_BANK]),
            (0xC000, self.banks[bank]),
        ];
        let build_mapping = |(first, memory)| Mapping {
            first,
            last: first + 0x3FFF,
            memory,
            offset: 0,
        };
        windows.map(build_mapping).to_vec()
    }

    /// Get the number of the visible ROM.
    ///
    /// # Returns
    /// 0 for the menu and the editor of the 128, 1 for the BASIC of the 48K.
    fn get_rom(&self) -> usize {
        usize::from(self.output & ROM_BIT != 0)
    }

    /// Get the number of the bank at `C000`.
    ///
    /// # Returns
    /// The number.
    fn get_bank(&self) -> usize {
        usize::from(self.output & BANK_BITS)
    }

    /// Get the number of the bank with the screen that is displayed.
    ///
    /// # Returns
    /// The number.
    fn get_screen_bank(&self) -> usize {
        if self.output & SCREEN_BIT == 0 {
            SCREEN_BANK
        } else {
            SECOND_SCREEN_BANK
        }
    }
}

impl Device for Paging {
    fn get_name(&self) -> &str {
        "paging"
    }

    fn reset(&mut self) {
        self.output = 0;
    }

    fn list_mappings(&self) -> Vec<Mapping> {
        self.build_mappings(self.get_rom(), self.get_bank())
    }

    fn list_possible_mappings(&self) -> Vec<Mapping> {
        let roms = (0..ROM_COUNT).map(|rom| (rom, SCREEN_BANK));
        let banks = (0..BANK_COUNT).map(|bank| (0, bank));
        let mut mappings: Vec<Mapping> = Vec::new();
        for (rom, bank) in roms.chain(banks) {
            for mapping in self.build_mappings(rom, bank) {
                if !mappings.contains(&mapping) {
                    mappings.push(mapping);
                }
            }
        }
        mappings
    }

    fn get_displayed_memory(&self) -> Option<MemoryHandle> {
        Some(self.banks[self.get_screen_bank()])
    }

    fn list_ports(&self) -> Vec<PortRange> {
        vec![PortRange {
            mask: PORT_MASK,
            value: 0x0000,
            usual_port: USUAL_PORT,
            input: "",
            output: "bank, screen, ROM and lock",
        }]
    }

    fn write_port(&mut self, port: u16, value: u8, _clock: u64) -> Effect {
        if port & PORT_MASK != 0 || self.output & LOCK_BIT != 0 {
            return Effect::None;
        }
        self.output = value;
        Effect::Changed
    }

    fn list_registers(&self) -> Vec<DeviceRegister> {
        let is_locked = self.output & LOCK_BIT != 0;
        vec![
            DeviceRegister {
                name: "rom",
                bits: 1,
                value: self.get_rom() as u32,
            },
            DeviceRegister {
                name: "bank",
                bits: 3,
                value: self.get_bank() as u32,
            },
            DeviceRegister {
                name: "screen",
                bits: 3,
                value: self.get_screen_bank() as u32,
            },
            DeviceRegister {
                name: "locked",
                bits: 1,
                value: u32::from(is_locked),
            },
        ]
    }

    /// This also works while the port is locked.
    fn set_register(&mut self, name: &str, value: u32) -> bool {
        let (mask, bits) = match (name, value) {
            ("rom", 0 | 1) => (ROM_BIT, value as u8 * ROM_BIT),
            ("bank", 0..=7) => (BANK_BITS, value as u8),
            ("screen", 5) => (SCREEN_BIT, 0),
            ("screen", 7) => (SCREEN_BIT, SCREEN_BIT),
            ("locked", 0 | 1) => (LOCK_BIT, value as u8 * LOCK_BIT),
            _ => return false,
        };
        self.output = self.output & !mask | bits;
        true
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/target/platform/spectrum/device/test_paging.rs"]
mod tests;
