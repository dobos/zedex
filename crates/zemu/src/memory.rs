//! The memory of a machine: ROMs and RAMs, and where the CPU sees them.

use std::error::Error;
use std::fmt;

use crate::target::Bus;

/// Number of 256-byte pages the CPU can address.
const PAGE_COUNT: usize = 256;
/// Size of a page in bytes.
const PAGE_SIZE: usize = 256;
/// Where nothing is, the CPU reads this page. It holds `FF`.
const EMPTY_PAGE: usize = 0;
/// Where the CPU cannot write, its bytes go to this page. Nobody reads it.
const LOST_PAGE: usize = PAGE_SIZE;

/// A memory size error reports memory that does not fit its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemorySizeError {
    /// Size of the memory in bytes.
    pub size: usize,
}

impl fmt::Display for MemorySizeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "memory of {} bytes is empty, too large for its address, \
             or not a multiple of 256",
            self.size
        )
    }
}

impl Error for MemorySizeError {}

/// A memory is a ROM or RAM that can be plugged into a machine.
#[derive(Clone, Debug)]
pub struct Memory {
    name: String,
    bytes: Vec<u8>,
    is_writable: bool,
    is_contended: bool,
}

impl Memory {
    /// Create a ROM.
    ///
    /// # Arguments
    /// * `name` - Its name, unique within a machine.
    /// * `bytes` - Contents.
    ///
    /// # Returns
    /// The new ROM.
    pub fn create_rom(name: &str, bytes: Vec<u8>) -> Self {
        Self {
            name: name.to_string(),
            bytes,
            is_writable: false,
            is_contended: false,
        }
    }

    /// Create a RAM filled with zeros.
    ///
    /// # Arguments
    /// * `name` - Its name, unique within a machine.
    /// * `size` - Size in bytes.
    ///
    /// # Returns
    /// The new RAM.
    pub fn create_ram(name: &str, size: usize) -> Self {
        Self {
            name: name.to_string(),
            bytes: vec![0; size],
            is_writable: true,
            is_contended: false,
        }
    }

    /// Choose whether a device uses this memory, too.
    ///
    /// # Arguments
    /// * `is_contended` - True if the CPU may have to wait for it. How long,
    ///   is in the delay table of the device.
    ///
    /// # Returns
    /// The memory.
    pub fn set_contended(mut self, is_contended: bool) -> Self {
        self.is_contended = is_contended;
        self
    }
}

/// A memory handle names one memory of a machine.
///
/// A device that switches or reads a memory gets its handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryHandle(usize);

/// A mapping makes a part of a memory visible to the CPU.
///
/// It starts and ends on 256-byte boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// First address of the CPU.
    pub first: u16,
    /// Last address of the CPU, included.
    pub last: u16,
    /// The memory.
    pub memory: MemoryHandle,
    /// Place in the memory that is visible at the first address.
    pub offset: usize,
}

/// A memory view shows a memory to the debugger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryView<'a> {
    /// Its name.
    pub name: &'a str,
    /// Current contents.
    pub bytes: &'a [u8],
    /// True for RAM.
    pub is_writable: bool,
    /// True if the CPU may have to wait for it.
    pub is_contended: bool,
}

/// A memory entry tells where a memory is in the bytes of the map.
struct MemoryEntry {
    name: String,
    start: usize,
    size: usize,
    is_writable: bool,
    is_contended: bool,
}

/// A memory map holds all memories of a machine and what the CPU sees.
///
/// # Details
/// The tables have one entry for each 256 bytes of the CPU. They are built
/// again only when a device switches something, so that an access only has to
/// look up one number.
pub struct MemoryMap {
    /// The empty page, the lost page and then all memories, one after the
    /// other.
    bytes: Vec<u8>,
    entries: Vec<MemoryEntry>,
    /// What is visible as long as no device covers it.
    fixed_mappings: Vec<Mapping>,
    /// Where the bytes are that the CPU reads in each page.
    read_starts: [usize; PAGE_COUNT],
    /// Where the bytes go that the CPU writes in each page.
    write_starts: [usize; PAGE_COUNT],
    /// True for each page that the CPU shares with a device.
    contended_pages: [bool; PAGE_COUNT],
    /// The memory that a device has chosen for the picture.
    displayed: Option<MemoryHandle>,
}

impl MemoryMap {
    /// Create a map without any memory.
    ///
    /// # Returns
    /// The new map. All reads give `FF`.
    pub(crate) fn new() -> Self {
        let mut bytes = vec![0xFF; PAGE_SIZE];
        bytes.resize(LOST_PAGE + PAGE_SIZE, 0);
        Self {
            bytes,
            entries: Vec::new(),
            fixed_mappings: Vec::new(),
            read_starts: [EMPTY_PAGE; PAGE_COUNT],
            write_starts: [LOST_PAGE; PAGE_COUNT],
            contended_pages: [false; PAGE_COUNT],
            displayed: None,
        }
    }

    /// Add a memory. The CPU does not see it yet.
    ///
    /// # Arguments
    /// * `memory` - The memory.
    ///
    /// # Returns
    /// Its handle.
    ///
    /// # Errors
    /// Fails if it is empty or its size is not a multiple of 256.
    pub(crate) fn add_memory(
        &mut self,
        memory: Memory,
    ) -> Result<MemoryHandle, MemorySizeError> {
        let size = memory.bytes.len();
        if size == 0 || !size.is_multiple_of(PAGE_SIZE) {
            return Err(MemorySizeError { size });
        }
        self.entries.push(MemoryEntry {
            name: memory.name,
            start: self.bytes.len(),
            size,
            is_writable: memory.is_writable,
            is_contended: memory.is_contended,
        });
        self.bytes.extend(memory.bytes);
        Ok(MemoryHandle(self.entries.len() - 1))
    }

    /// Make a whole memory visible from now on.
    ///
    /// # Arguments
    /// * `first` - Address of its first byte.
    /// * `memory` - The memory.
    ///
    /// # Errors
    /// Fails if the memory does not fit there.
    pub(crate) fn place_memory(
        &mut self,
        first: u16,
        memory: MemoryHandle,
    ) -> Result<(), MemorySizeError> {
        let size = self.entries[memory.0].size;
        let last = usize::from(first) + size - 1;
        match u16::try_from(last) {
            Ok(last) if usize::from(first).is_multiple_of(PAGE_SIZE) => {
                self.fixed_mappings.push(Mapping {
                    first,
                    last,
                    memory,
                    offset: 0,
                });
                Ok(())
            }
            _ => Err(MemorySizeError { size }),
        }
    }

    /// Build the tables again.
    ///
    /// # Arguments
    /// * `mappings` - What the devices make visible. A later one covers an
    ///   earlier one, and all of them cover the memories with a fixed place.
    ///
    /// # Details
    /// A ROM covers only what the CPU reads. What it writes goes to the RAM
    /// below, if there is one.
    pub(crate) fn refresh(
        &mut self,
        mappings: impl IntoIterator<Item = Mapping>,
    ) {
        self.read_starts = [EMPTY_PAGE; PAGE_COUNT];
        self.write_starts = [LOST_PAGE; PAGE_COUNT];
        self.contended_pages = [false; PAGE_COUNT];
        let fixed_mappings = self.fixed_mappings.iter().copied();
        for mapping in fixed_mappings.chain(mappings) {
            let entry = &self.entries[mapping.memory.0];
            let part = &self.bytes[entry.start..entry.start + entry.size];
            debug_assert!(
                mapping.offset + usize::from(mapping.last - mapping.first)
                    < part.len()
            );
            let pages = get_page(mapping.first)..=get_page(mapping.last);
            let first_start = entry.start + mapping.offset;
            for (index, page) in pages.enumerate() {
                let start = first_start + index * PAGE_SIZE;
                self.read_starts[page] = start;
                if entry.is_writable {
                    self.write_starts[page] = start;
                }
                self.contended_pages[page] = entry.is_contended;
            }
        }
    }

    /// Choose the memory for the picture.
    ///
    /// # Arguments
    /// * `memory` - The memory, or nothing if no device chooses one.
    pub(crate) fn set_displayed_memory(
        &mut self,
        memory: Option<MemoryHandle>,
    ) {
        self.displayed = memory;
    }

    /// Get the memory for the picture.
    ///
    /// # Returns
    /// The memory, or nothing if no device chooses one. The video device then
    /// uses the one it knows.
    pub fn get_displayed_memory(&self) -> Option<MemoryHandle> {
        self.displayed
    }

    /// Read a byte for the CPU.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The byte, or `FF` where nothing is.
    #[inline(always)]
    pub fn read_byte(&self, address: u16) -> u8 {
        self.bytes[self.read_starts[get_page(address)] | get_offset(address)]
    }

    /// Store a byte for the CPU.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    /// * `value` - The byte. It is lost where no RAM is.
    #[inline(always)]
    pub(crate) fn write_byte(&mut self, address: u16, value: u8) {
        let start = self.write_starts[get_page(address)];
        self.bytes[start | get_offset(address)] = value;
    }

    /// Change a byte that the CPU sees, even in ROM.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if there is memory.
    pub(crate) fn poke_byte(&mut self, address: u16, value: u8) -> bool {
        let start = self.read_starts[get_page(address)];
        if start == EMPTY_PAGE {
            return false;
        }
        self.bytes[start | get_offset(address)] = value;
        true
    }

    /// Check whether the CPU can write to an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// True for RAM, false for ROM and where nothing is.
    pub fn is_writable(&self, address: u16) -> bool {
        self.write_starts[get_page(address)] != LOST_PAGE
    }

    /// Check whether the CPU may have to wait for an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// True if a device uses this memory, too.
    #[inline(always)]
    pub fn is_contended(&self, address: u16) -> bool {
        self.contended_pages[get_page(address)]
    }

    /// Get the contents of a memory, no matter whether the CPU sees it.
    ///
    /// # Arguments
    /// * `memory` - The memory.
    ///
    /// # Returns
    /// All its bytes.
    pub fn get_bytes(&self, memory: MemoryHandle) -> &[u8] {
        let entry = &self.entries[memory.0];
        &self.bytes[entry.start..entry.start + entry.size]
    }

    /// List all memories of the machine.
    ///
    /// # Returns
    /// The memories in the order they were added.
    pub fn list_memories(&self) -> Vec<MemoryHandle> {
        (0..self.entries.len()).map(MemoryHandle).collect()
    }

    /// Get a memory with its name and properties.
    ///
    /// # Arguments
    /// * `memory` - The memory.
    ///
    /// # Returns
    /// What the debugger shows.
    pub fn get_view(&self, memory: MemoryHandle) -> MemoryView<'_> {
        let entry = &self.entries[memory.0];
        MemoryView {
            name: &entry.name,
            bytes: self.get_bytes(memory),
            is_writable: entry.is_writable,
            is_contended: entry.is_contended,
        }
    }

    /// Find a memory by its name.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Returns
    /// The memory, or nothing if none has this name.
    pub fn find_memory(&self, name: &str) -> Option<MemoryHandle> {
        let index = self.entries.iter().position(|entry| entry.name == name)?;
        Some(MemoryHandle(index))
    }

    /// Find out which memory the CPU reads at an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The memory and the place in it, or nothing where no memory is.
    pub fn locate_address(
        &self,
        address: u16,
    ) -> Option<(MemoryHandle, usize)> {
        let start = self.read_starts[get_page(address)];
        // The empty page comes before all entries.
        let index = self.entries.iter().position(|entry| {
            (entry.start..entry.start + entry.size).contains(&start)
        })?;
        let offset = start - self.entries[index].start + get_offset(address);
        Some((MemoryHandle(index), offset))
    }

    /// List where the CPU can read a memory at present.
    ///
    /// # Arguments
    /// * `memory` - The memory.
    ///
    /// # Returns
    /// The parts in ascending order of their addresses. Empty if the memory
    /// is hidden, several if it is visible more than once.
    pub fn list_mappings(&self, memory: MemoryHandle) -> Vec<Mapping> {
        let mut mappings: Vec<Mapping> = Vec::new();
        for page in 0..=u8::MAX {
            let first = u16::from_be_bytes([page, 0]);
            let last = u16::from_be_bytes([page, u8::MAX]);
            let Some((found, offset)) = self.locate_address(first) else {
                continue;
            };
            if found != memory {
                continue;
            }
            match mappings.last_mut() {
                Some(mapping)
                    if mapping.last.checked_add(1) == Some(first)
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

/// Get the number of the 256-byte page that holds an address.
///
/// # Arguments
/// * `address` - The address.
///
/// # Returns
/// The page number.
fn get_page(address: u16) -> usize {
    usize::from(address >> 8)
}

/// Get the place of an address in its page.
///
/// # Arguments
/// * `address` - The address.
///
/// # Returns
/// The number of bytes before it in the page.
fn get_offset(address: u16) -> usize {
    usize::from(address & 0xFF)
}

/// A flat memory is 64K of RAM without any other hardware.
///
/// It is a minimal machine for testing the CPU and compiled programs. Ports
/// read as `FF` and ignore writes.
pub struct FlatMemory {
    /// All bytes that the CPU can address.
    pub bytes: Vec<u8>,
    /// T-states since the start.
    pub clock: u64,
}

impl Default for FlatMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl FlatMemory {
    /// Create a memory filled with zeros.
    ///
    /// # Returns
    /// The new memory.
    pub fn new() -> Self {
        Self {
            bytes: vec![0; 0x10000],
            clock: 0,
        }
    }

    /// Load bytes into memory.
    ///
    /// # Arguments
    /// * `address` - Address of the first byte.
    /// * `bytes` - Bytes to copy. They must fit below the top of memory.
    pub fn load_bytes(&mut self, address: u16, bytes: &[u8]) {
        let start = usize::from(address);
        self.bytes[start..start + bytes.len()].copy_from_slice(bytes);
    }
}

impl Bus for FlatMemory {
    fn fetch_opcode(&mut self, address: u16) -> u8 {
        self.clock += 4;
        self.bytes[usize::from(address)]
    }

    fn read_memory(&mut self, address: u16) -> u8 {
        self.clock += 3;
        self.bytes[usize::from(address)]
    }

    fn write_memory(&mut self, address: u16, value: u8) {
        self.clock += 3;
        self.bytes[usize::from(address)] = value;
    }

    fn read_port(&mut self, _port: u16) -> u8 {
        self.clock += 4;
        0xFF
    }

    fn write_port(&mut self, _port: u16, _value: u8) {
        self.clock += 4;
    }

    fn wait(&mut self, _address: u16, cycles: u32) {
        self.clock += u64::from(cycles);
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_memory.rs"]
mod tests;
