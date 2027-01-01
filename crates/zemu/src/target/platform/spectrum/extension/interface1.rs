//! The ROM of the Interface 1, which hides that of the Spectrum for a while.
//!
//! Its ports do not answer, because there are no Microdrives, no network and
//! no serial port. The facts are in `docs/agent/plan/memory_banks.md`.

use crate::device::{Device, DeviceRegister, Effect, FetchSwitch};
use crate::machine::Machine;
use crate::memory::{Mapping, Memory, MemoryHandle};

/// Size of the ROM in bytes.
const ROM_SIZE: usize = 0x2000;
/// First addresses at which the ROM is visible. It is there twice.
const FIRST_ADDRESSES: [u16; 2] = [0x0000, 0x2000];
/// Name of the ROM.
pub const ROM_NAME: &str = "if1";

/// Addresses from which a fetch makes the ROM visible: an error in BASIC, and
/// closing a stream.
const ENTRY_ADDRESSES: [u16; 2] = [0x0008, 0x1708];
/// Address from which a fetch hides the ROM. There is a `RET`, which still
/// comes from this ROM.
const EXIT_ADDRESS: u16 = 0x0700;

/// An Interface 1 decides whether its ROM is visible.
pub struct Interface1 {
    rom: MemoryHandle,
    is_visible: bool,
}

impl Interface1 {
    /// Plug an Interface 1 into a machine.
    ///
    /// # Arguments
    /// * `machine` - The machine. It must be complete, because the ROM covers
    ///   only what is there already.
    /// * `rom` - Contents of the ROM.
    ///
    /// # Errors
    /// Fails if the ROM has another size than 8K.
    pub fn connect(machine: &mut Machine, rom: Vec<u8>) -> Result<(), String> {
        let size = rom.len();
        if size != ROM_SIZE {
            return Err(format!(
                "the ROM of the Interface 1 has {ROM_SIZE} bytes, but the \
                 file has {size}"
            ));
        }
        let rom = machine
            .add_memory(Memory::create_rom(ROM_NAME, rom))
            .map_err(|error| error.to_string())?;
        machine.add_device(Self {
            rom,
            is_visible: false,
        });
        Ok(())
    }

    /// Show or hide the ROM.
    ///
    /// # Arguments
    /// * `is_visible` - True to show it.
    ///
    /// # Returns
    /// Whether this is a change.
    fn show(&mut self, is_visible: bool) -> Effect {
        if self.is_visible == is_visible {
            return Effect::None;
        }
        self.is_visible = is_visible;
        Effect::Changed
    }
}

impl Device for Interface1 {
    fn get_name(&self) -> &str {
        "interface1"
    }

    fn reset(&mut self) {
        self.is_visible = false;
    }

    fn list_mappings(&self) -> Vec<Mapping> {
        if self.is_visible {
            self.list_possible_mappings()
        } else {
            Vec::new()
        }
    }

    fn list_possible_mappings(&self) -> Vec<Mapping> {
        let build_mapping = |first| Mapping {
            first,
            last: first + (ROM_SIZE as u16 - 1),
            memory: self.rom,
            offset: 0,
        };
        FIRST_ADDRESSES.map(build_mapping).to_vec()
    }

    fn is_watching_fetches(&self) -> bool {
        true
    }

    fn list_fetch_switches(&self) -> Vec<FetchSwitch> {
        if self.is_visible {
            return Vec::new();
        }
        vec![FetchSwitch {
            addresses: ENTRY_ADDRESSES.to_vec(),
            mappings: self.list_possible_mappings(),
        }]
    }

    fn begin_fetch(&mut self, address: u16) -> Effect {
        if ENTRY_ADDRESSES.contains(&address) {
            self.show(true)
        } else {
            Effect::None
        }
    }

    fn end_fetch(&mut self, address: u16) -> Effect {
        if address == EXIT_ADDRESS {
            self.show(false)
        } else {
            Effect::None
        }
    }

    fn list_registers(&self) -> Vec<DeviceRegister> {
        vec![DeviceRegister {
            name: "visible",
            bits: 1,
            value: u32::from(self.is_visible),
        }]
    }
}
