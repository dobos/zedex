//! What the user can mean with an address if a machine has memory banks.

use crate::debug::symbols::Symbols;
use crate::machine::Machine;
use crate::memory::{Location, Mapping, MemoryHandle, MemoryLayout, MemoryMap};

/// A place is where the user wants to stop or to look.
///
/// An address alone can be converted into a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// `C123`: an address of the CPU, whatever memory is there.
    Address(u16),
    /// `3:C123`: an address of the CPU with a certain memory there.
    Visible {
        /// The address. The memory can be there.
        address: u16,
        /// The memory.
        memory: MemoryHandle,
    },
    /// `3@0123`: a byte of a memory, wherever the CPU sees it.
    Stored {
        /// The memory.
        memory: MemoryHandle,
        /// Place of the byte in the memory.
        offset: usize,
    },
}

impl From<u16> for Place {
    fn from(address: u16) -> Self {
        Self::Address(address)
    }
}

impl From<Location> for Place {
    fn from(location: Location) -> Self {
        let Location { address, memory } = location;
        match memory {
            Some(memory) => Self::Visible { address, memory },
            None => Self::Address(address),
        }
    }
}

impl Place {
    /// Leave out the memory if the machine cannot switch any.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// The same place. Without banks, equal places are then really equal.
    pub fn strip_memory(self, map: &MemoryMap) -> Self {
        if map.has_banks() {
            return self;
        }
        match self.list_addresses(map).first() {
            Some(address) => Self::Address(*address),
            None => self,
        }
    }

    /// List where the place can be.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// The addresses of the CPU. A bank can have several.
    pub fn list_addresses(self, map: &MemoryMap) -> Vec<u16> {
        match self {
            Self::Address(address) | Self::Visible { address, .. } => {
                vec![address]
            }
            Self::Stored { memory, offset } => {
                let mappings = map.list_possible_mappings(memory).into_iter();
                mappings
                    .filter_map(|mapping| find_address(&mapping, offset))
                    .collect()
            }
        }
    }

    /// Check whether the CPU is at this place.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    /// * `pc` - Address of the next instruction.
    ///
    /// # Returns
    /// True if it is.
    pub fn is_reached(self, map: &MemoryMap, pc: u16) -> bool {
        match self {
            Self::Address(address) => pc == address,
            Self::Visible { address, .. } if pc != address => false,
            _ => {
                let layout = map.get_fetch_layout(pc);
                self.is_at(map.get_earlier_layout(layout), pc)
            }
        }
    }

    /// Check whether an address leads to this place.
    ///
    /// # Arguments
    /// * `layout` - What the CPU sees.
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// True if this place is there.
    fn is_at(self, layout: &MemoryLayout, address: u16) -> bool {
        match self {
            Self::Address(other) => address == other,
            Self::Visible {
                address: other,
                memory,
            } => {
                address == other
                    && layout.locate(address).memory == Some(memory)
            }
            Self::Stored { memory, offset } => {
                layout.find_byte(address) == Some((memory, offset))
            }
        }
    }

    /// Check whether the CPU sees this place now.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// True if the memory is there.
    pub fn is_visible(self, map: &MemoryMap) -> bool {
        let addresses = self.list_addresses(map).into_iter();
        addresses
            .into_iter()
            .any(|address| self.is_at(map.get_layout(), address))
    }

    /// Find the byte in its memory.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// The memory and the place in it. Nothing for an address alone, because
    /// this is always what the CPU sees.
    pub fn find_byte(self, map: &MemoryMap) -> Option<(MemoryHandle, usize)> {
        match self {
            Self::Address(_) => None,
            Self::Visible { address, memory } => {
                let mapping = find_mapping(map, memory, address)?;
                let distance = usize::from(address - mapping.first);
                Some((memory, mapping.offset + distance))
            }
            Self::Stored { memory, offset } => Some((memory, offset)),
        }
    }

    /// Build what the CPU sees when this place is visible.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// The address of the CPU, and the layout. It is the current one if the
    /// place is visible already. Nothing if the memory can be nowhere.
    pub fn build_layout(self, map: &MemoryMap) -> Option<(u16, MemoryLayout)> {
        let addresses = self.list_addresses(map);
        let mut visible = addresses.iter();
        let visible =
            visible.find(|address| self.is_at(map.get_layout(), **address));
        let address = *visible.or(addresses.first())?;
        let mut layout = map.get_layout().clone();
        if visible.is_none()
            && let Some((memory, _)) = self.find_byte(map)
        {
            layout.insert(&find_mapping(map, memory, address)?);
        }
        Some((address, layout))
    }

    /// Format the place as the user can enter it.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// A text such as `C123`, `3:C123` or `3@0123`.
    pub fn format(self, map: &MemoryMap) -> String {
        let get_name = |memory| map.get_view(memory).name;
        match self {
            Self::Address(address) => format!("{address:04X}"),
            Self::Visible { address, memory } => {
                format!("{}:{address:04X}", get_name(memory))
            }
            Self::Stored { memory, offset } => {
                format!("{}@{offset:04X}", get_name(memory))
            }
        }
    }
}

/// Find where a memory has to be so that an address belongs to it.
///
/// # Arguments
/// * `map` - The memories of the machine.
/// * `memory` - The memory.
/// * `address` - Address of the CPU.
///
/// # Returns
/// The mapping, or nothing if the memory is never there.
pub fn find_mapping(
    map: &MemoryMap,
    memory: MemoryHandle,
    address: u16,
) -> Option<Mapping> {
    let mappings = map.list_possible_mappings(memory).into_iter();
    mappings
        .into_iter()
        .find(|mapping| (mapping.first..=mapping.last).contains(&address))
}

/// Find the address of a byte of a memory.
///
/// # Arguments
/// * `mapping` - Where the memory is.
/// * `offset` - Place of the byte in the memory.
///
/// # Returns
/// The address of the CPU, or nothing if this part shows other bytes.
fn find_address(mapping: &Mapping, offset: usize) -> Option<u16> {
    let distance = u16::try_from(offset.checked_sub(mapping.offset)?).ok()?;
    let address = mapping.first.checked_add(distance)?;
    (address <= mapping.last).then_some(address)
}

/// A condition decides whether the machine stops at a breakpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition {
    /// The place to look at.
    pub place: Place,
    /// The byte that has to be there. Without it, the CPU only has to see
    /// the place.
    pub value: Option<u8>,
}

impl Condition {
    /// Check the condition.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Returns
    /// True if the machine should stop.
    pub fn is_met(self, machine: &Machine) -> bool {
        let map = machine.get_memory_map();
        match (self.value, self.place) {
            (None, place) => place.is_visible(map),
            (Some(value), Place::Address(address)) => {
                machine.peek_memory(address) == value
            }
            (Some(value), place) => {
                place.find_byte(map).is_some_and(|(memory, offset)| {
                    map.get_bytes(memory).get(offset) == Some(&value)
                })
            }
        }
    }

    /// Format the condition as the user can enter it.
    ///
    /// # Arguments
    /// * `map` - The memories of the machine.
    ///
    /// # Returns
    /// A text such as `if 3:C000` or `if 3@0123 == 05`.
    pub fn format(self, map: &MemoryMap) -> String {
        let place = self.place.format(map);
        match self.value {
            None => format!("if {place}"),
            Some(value) => format!("if {place} == {value:02X}"),
        }
    }
}

/// An address view connects addresses with memories and names.
///
/// It is what the CPU sees at one moment, which can be in the past.
#[derive(Clone, Copy)]
pub struct AddressView<'a> {
    /// All names and source lines.
    pub symbols: &'a Symbols,
    /// The memories of the machine.
    pub map: &'a MemoryMap,
    /// Which of them the CPU sees.
    pub layout: &'a MemoryLayout,
}

impl AddressView<'_> {
    /// Add the memory to an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The location.
    pub fn locate(&self, address: u16) -> Location {
        self.layout.locate(address)
    }

    /// Format an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The number, on a machine with memory banks with the memory in front of
    /// it, such as `3:C123`.
    pub fn format_number(&self, address: u16) -> String {
        let place = match self.locate(address).memory {
            Some(memory) if self.map.has_banks() => {
                Place::Visible { address, memory }
            }
            _ => Place::Address(address),
        };
        place.format(self.map)
    }

    /// Get the width of a column with addresses.
    ///
    /// # Returns
    /// The number of characters of the longest one.
    pub fn get_number_width(&self) -> usize {
        let memories = self.map.list_memories().into_iter();
        let names = memories.map(|memory| self.map.get_view(memory).name.len());
        match names.max() {
            Some(length) if self.map.has_banks() => length + 5,
            _ => 4,
        }
    }

    /// Describe an address with the name before it.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// A text such as `print_text+5`, or nothing if the address belongs to no
    /// program.
    pub fn describe_address(&self, address: u16) -> Option<String> {
        self.symbols.describe_address(self.locate(address))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/debug/test_places.rs"]
mod tests;
