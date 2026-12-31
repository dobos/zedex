//! Which memory the CPU sees at each address, now or at another moment.

use super::{Mapping, MemoryHandle, PAGE_COUNT, PAGE_SIZE};

/// A location is an address of the CPU together with the memory that is there.
///
/// An address alone can be converted into a location. Its memory is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    /// Address of the CPU.
    pub address: u16,
    /// The memory, or nothing if it is unknown or there is none.
    pub memory: Option<MemoryHandle>,
}

impl From<u16> for Location {
    fn from(address: u16) -> Self {
        Self {
            address,
            memory: None,
        }
    }
}

/// A layout handle names one of the layouts that a machine has had.
///
/// It is much smaller than the layout, so each entry of a history can have
/// one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayoutHandle(pub(super) u16);

/// A memory layout tells which memory the CPU sees at each address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryLayout {
    /// For each 256 bytes of the CPU the memory and the place in it.
    pages: Vec<Option<(MemoryHandle, usize)>>,
}

impl MemoryLayout {
    /// Create a layout.
    ///
    /// # Arguments
    /// * `mappings` - What is visible. A later one covers an earlier one.
    ///
    /// # Returns
    /// The new layout.
    pub(super) fn new(mappings: &[Mapping]) -> Self {
        let mut layout = Self {
            pages: vec![None; PAGE_COUNT],
        };
        for mapping in mappings {
            layout.insert(mapping);
        }
        layout
    }

    /// Make a part of a memory visible.
    ///
    /// # Arguments
    /// * `mapping` - The part. It covers what was there before.
    pub fn insert(&mut self, mapping: &Mapping) {
        let pages =
            super::get_page(mapping.first)..=super::get_page(mapping.last);
        for (index, page) in pages.enumerate() {
            let offset = mapping.offset + index * PAGE_SIZE;
            self.pages[page] = Some((mapping.memory, offset));
        }
    }

    /// Take over a part of another layout.
    ///
    /// # Arguments
    /// * `other` - The other layout.
    /// * `first` - First address of the part. The part begins and ends with
    ///   whole pages of 256 bytes.
    /// * `last` - Last address of the part.
    pub fn copy_part(&mut self, other: &Self, first: u16, last: u16) {
        let pages = super::get_page(first)..=super::get_page(last);
        self.pages[pages.clone()].copy_from_slice(&other.pages[pages]);
    }

    /// Add the memory to an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The location.
    pub fn locate(&self, address: u16) -> Location {
        let page = self.pages[super::get_page(address)];
        Location {
            address,
            memory: page.map(|(memory, _)| memory),
        }
    }

    /// Find the byte at an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The memory and the place in it, or nothing where no memory is.
    pub fn find_byte(&self, address: u16) -> Option<(MemoryHandle, usize)> {
        let page = self.pages[super::get_page(address)];
        page.map(|(memory, start)| (memory, start + super::get_offset(address)))
    }

    /// List the parts of memories that the CPU sees.
    ///
    /// # Returns
    /// The parts in ascending order of their addresses. A memory that is
    /// visible more than once has several.
    pub fn list_mappings(&self) -> Vec<Mapping> {
        let mut mappings: Vec<Mapping> = Vec::new();
        for page in 0..=u8::MAX {
            let first = u16::from_be_bytes([page, 0]);
            let last = u16::from_be_bytes([page, u8::MAX]);
            let Some((memory, offset)) = self.find_byte(first) else {
                continue;
            };
            match mappings.last_mut() {
                Some(mapping)
                    if mapping.memory == memory
                        && mapping.last.checked_add(1) == Some(first)
                        && mapping.offset
                            + usize::from(first - mapping.first)
                            == offset =>
                {
                    mapping.last = last;
                }
                _ => mappings.push(Mapping {
                    first,
                    last,
                    memory,
                    offset,
                }),
            }
        }
        mappings
    }
}

#[cfg(test)]
#[path = "../../tests/unit/memory/test_layout.rs"]
mod tests;
