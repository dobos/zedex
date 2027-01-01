//! The paging of the larger models: which ROM and which banks the CPU sees.
//!
//! It has no memory. It only stores the last byte written to each port and
//! derives everything from them. The 128 and +2 have one port, the +2A and +3
//! a second one. The facts are from the FAQ of comp.sys.sinclair, see
//! `docs/agent/plan/memory_banks.md`.

use crate::device::{Device, DeviceRegister, Effect, PortRange};
use crate::memory::{Mapping, MemoryHandle};

/// Number of banks of RAM.
pub const BANK_COUNT: usize = 8;
/// The bank at `4000`. It begins with the normal screen.
pub const SCREEN_BANK: usize = 5;
/// The bank that begins with the second screen.
const SECOND_SCREEN_BANK: usize = 7;
/// The bank at `8000`.
const MIDDLE_BANK: usize = 2;

/// The port for bank, screen, ROM and lock. Only A15 and A1 are looked at.
const PORT_128: PortRange = PortRange {
    mask: 0x8002,
    value: 0x0000,
    usual_port: 0x7FFD,
    input: "",
    output: "bank, screen, ROM and lock",
};
/// The same port of the +2A and +3, which look at A14, too.
const FIRST_PORT: PortRange = PortRange {
    mask: 0xC002,
    value: 0x4000,
    ..PORT_128
};
/// The second port of the +2A and +3.
const SECOND_PORT: PortRange = PortRange {
    mask: 0xF002,
    value: 0x1000,
    usual_port: 0x1FFD,
    input: "",
    output: "ROM, or only RAM",
};

/// Bits of the port with the bank at `C000`.
const BANK_BITS: u8 = 0x07;
/// Bit of the port that shows the second screen.
const SCREEN_BIT: u8 = 0x08;
/// Bit of the port that selects the ROM: the low bit of its number.
const ROM_BIT: u8 = 0x10;
/// Bit of the port that locks the paging until the next reset.
const LOCK_BIT: u8 = 0x20;

/// Bit of the second port that replaces the ROM by RAM.
const RAM_BIT: u8 = 0x01;
/// Bits of the second port that choose one of `RAM_LAYOUTS` then.
const LAYOUT_BITS: u8 = 0x06;
/// Bit of the second port with the high bit of the ROM number otherwise.
const HIGH_ROM_BIT: u8 = 0x04;
/// The banks in all four windows if there is no ROM.
const RAM_LAYOUTS: [[usize; 4]; 4] =
    [[0, 1, 2, 3], [4, 5, 6, 7], [4, 5, 6, 3], [4, 7, 6, 3]];

/// A paging selects the memories that the CPU and the ULA use.
pub struct Paging {
    roms: Vec<MemoryHandle>,
    banks: [MemoryHandle; BANK_COUNT],
    /// Last value written to the port before it was locked.
    output: u8,
    /// The same for the second port. Always 0 if there is none.
    second_output: u8,
}

impl Paging {
    /// Create the paging. ROM 0 and bank 0 are visible.
    ///
    /// # Arguments
    /// * `roms` - The ROMs, each of 16K: 2 for the board of the 128, or 4 for
    ///   that of the +3, which has the second port.
    /// * `banks` - The banks of RAM, each of 16K.
    ///
    /// # Returns
    /// The new paging.
    pub fn new(
        roms: Vec<MemoryHandle>,
        banks: [MemoryHandle; BANK_COUNT],
    ) -> Self {
        assert!(matches!(roms.len(), 2 | 4), "no board has other numbers");
        Self {
            roms,
            banks,
            output: 0,
            second_output: 0,
        }
    }

    /// List what is visible with a certain choice, if there is a ROM.
    ///
    /// # Arguments
    /// * `rom` - Number of the ROM.
    /// * `bank` - Number of the bank at `C000`.
    ///
    /// # Returns
    /// The mappings of all four windows.
    pub fn build_mappings(&self, rom: usize, bank: usize) -> Vec<Mapping> {
        fill_windows([
            self.roms[rom],
            self.banks[SCREEN_BANK],
            self.banks[MIDDLE_BANK],
            self.banks[bank],
        ])
    }

    /// List what is visible if there is no ROM.
    ///
    /// # Arguments
    /// * `layout` - Which of `RAM_LAYOUTS`.
    ///
    /// # Returns
    /// The mappings of all four windows.
    fn build_ram_mappings(&self, layout: usize) -> Vec<Mapping> {
        fill_windows(RAM_LAYOUTS[layout].map(|bank| self.banks[bank]))
    }

    /// Check whether this is the board of the +2A and +3.
    ///
    /// # Returns
    /// True if there is a second port.
    fn has_second_port(&self) -> bool {
        self.roms.len() == 4
    }

    /// Get the layout without ROM that is chosen.
    ///
    /// # Returns
    /// Which of `RAM_LAYOUTS`, or nothing if there is a ROM.
    fn get_ram_layout(&self) -> Option<usize> {
        let layout = usize::from((self.second_output & LAYOUT_BITS) >> 1);
        (self.second_output & RAM_BIT != 0).then_some(layout)
    }

    /// Get the number of the visible ROM.
    ///
    /// # Returns
    /// 0 for the menu and the editor, the highest one for the BASIC of the
    /// 48K. Without a meaning if there is no ROM.
    fn get_rom(&self) -> usize {
        let low = usize::from(self.output & ROM_BIT != 0);
        let high = usize::from(self.second_output & HIGH_ROM_BIT != 0);
        high * 2 + low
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
        self.second_output = 0;
    }

    fn list_mappings(&self) -> Vec<Mapping> {
        match self.get_ram_layout() {
            Some(layout) => self.build_ram_mappings(layout),
            None => self.build_mappings(self.get_rom(), self.get_bank()),
        }
    }

    fn list_possible_mappings(&self) -> Vec<Mapping> {
        let roms = (0..self.roms.len()).map(|rom| (rom, SCREEN_BANK));
        let banks = (0..BANK_COUNT).map(|bank| (0, bank));
        let mut all: Vec<Mapping> = roms
            .chain(banks)
            .flat_map(|(rom, bank)| self.build_mappings(rom, bank))
            .collect();
        // The usual places come first, so the debugger prefers them.
        if self.has_second_port() {
            let layouts = 0..RAM_LAYOUTS.len();
            all.extend(layouts.flat_map(|one| self.build_ram_mappings(one)));
        }
        let mut mappings: Vec<Mapping> = Vec::new();
        for mapping in all {
            if !mappings.contains(&mapping) {
                mappings.push(mapping);
            }
        }
        mappings
    }

    fn get_displayed_memory(&self) -> Option<MemoryHandle> {
        Some(self.banks[self.get_screen_bank()])
    }

    fn list_ports(&self) -> Vec<PortRange> {
        if self.has_second_port() {
            vec![FIRST_PORT, SECOND_PORT]
        } else {
            vec![PORT_128]
        }
    }

    fn write_port(&mut self, port: u16, value: u8, _clock: u64) -> Effect {
        if self.output & LOCK_BIT != 0 {
            return Effect::None;
        }
        let is_meant = |range: PortRange| port & range.mask == range.value;
        let first_port = if self.has_second_port() {
            FIRST_PORT
        } else {
            PORT_128
        };
        if is_meant(first_port) {
            self.output = value;
        } else if self.has_second_port() && is_meant(SECOND_PORT) {
            self.second_output = value;
        } else {
            return Effect::None;
        }
        Effect::Changed
    }

    fn list_registers(&self) -> Vec<DeviceRegister> {
        let is_locked = self.output & LOCK_BIT != 0;
        let mut registers = vec![
            DeviceRegister {
                name: "rom",
                bits: if self.has_second_port() { 2 } else { 1 },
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
        ];
        if self.has_second_port() {
            let layout = self.get_ram_layout();
            registers.push(DeviceRegister {
                name: "ram_only",
                bits: 3,
                value: layout.map_or(0, |layout| layout as u32 + 1),
            });
        }
        registers
    }

    /// This also works while the ports are locked.
    fn set_register(&mut self, name: &str, value: u32) -> bool {
        let (mask, bits) = match (name, value) {
            ("rom", 0..=3) => {
                // Without a ROM, its high bit has another meaning.
                if value as usize >= self.roms.len()
                    || self.get_ram_layout().is_some()
                {
                    return false;
                }
                let high = (value as u8 >> 1) * HIGH_ROM_BIT;
                self.second_output = self.second_output & !HIGH_ROM_BIT | high;
                (ROM_BIT, (value as u8 & 1) * ROM_BIT)
            }
            ("ram_only", 0..=4) if self.has_second_port() => {
                // 0 is a layout with a ROM, 1 to 4 are those without.
                let bits = match value as u8 {
                    0 => 0,
                    number => (number - 1) << 1 | RAM_BIT,
                };
                let mask = RAM_BIT | LAYOUT_BITS;
                self.second_output = self.second_output & !mask | bits;
                return true;
            }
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

/// Put a memory into each of the four windows.
///
/// # Arguments
/// * `memories` - The memories, from the lowest address on.
///
/// # Returns
/// The mappings.
fn fill_windows(memories: [MemoryHandle; 4]) -> Vec<Mapping> {
    let build_mapping = |(number, memory)| {
        let first = number as u16 * 0x4000;
        Mapping {
            first,
            last: first + 0x3FFF,
            memory,
            offset: 0,
        }
    };
    memories
        .into_iter()
        .enumerate()
        .map(build_mapping)
        .collect()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/target/platform/spectrum/device/test_paging.rs"]
mod tests;
