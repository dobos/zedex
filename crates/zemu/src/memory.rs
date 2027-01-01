//! The memory of a machine: ROMs and RAMs, and where the CPU sees them.

mod layout;

use std::error::Error;
use std::fmt;

pub use layout::{LayoutHandle, Location, MemoryLayout};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
    /// All layouts so far, each with the mappings from which it was made.
    /// There are few, because a machine has few memories.
    layouts: Vec<(Vec<Mapping>, MemoryLayout)>,
    /// The layout that the CPU sees now.
    layout: LayoutHandle,
    /// The layouts that a fetch from certain addresses would switch to.
    fetch_layouts: Vec<(u16, LayoutHandle)>,
    /// Everything that devices can ever make visible.
    possible_mappings: Vec<Mapping>,
    /// What programs find if they switch nothing, if this was chosen.
    program_mappings: Vec<Mapping>,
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
            layouts: vec![(Vec::new(), MemoryLayout::new(&[]))],
            layout: LayoutHandle(0),
            fetch_layouts: Vec::new(),
            possible_mappings: Vec::new(),
            program_mappings: Vec::new(),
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
        let mappings: Vec<Mapping> = fixed_mappings.chain(mappings).collect();
        for mapping in &mappings {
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
        self.layout = self.add_layout(mappings);
        self.fetch_layouts.clear();
    }

    /// Keep a layout.
    ///
    /// # Arguments
    /// * `mappings` - The mappings from which it is made.
    ///
    /// # Returns
    /// Its handle, which is the old one if it is known already.
    fn add_layout(&mut self, mappings: Vec<Mapping>) -> LayoutHandle {
        let mut layouts = self.layouts.iter();
        let number = layouts.position(|(other, _)| *other == mappings);
        let number = number.unwrap_or_else(|| {
            let layout = MemoryLayout::new(&mappings);
            self.layouts.push((mappings, layout));
            self.layouts.len() - 1
        });
        LayoutHandle(number as u16)
    }

    /// Set what a fetch from certain addresses would make visible. It is
    /// forgotten when the tables are built again.
    ///
    /// # Arguments
    /// * `addresses` - The addresses.
    /// * `mappings` - What the devices would make visible, as for `refresh`.
    pub(crate) fn add_fetch_layout(
        &mut self,
        addresses: &[u16],
        mappings: impl IntoIterator<Item = Mapping>,
    ) {
        let fixed_mappings = self.fixed_mappings.iter().copied();
        let mappings = fixed_mappings.chain(mappings).collect();
        let layout = self.add_layout(mappings);
        let addresses = addresses.iter();
        self.fetch_layouts
            .extend(addresses.map(|address| (*address, layout)));
    }

    /// Get the layout that an instruction sees.
    ///
    /// # Arguments
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// The handle. It differs from the layout that the CPU sees now if a
    /// device switches something when the opcode is fetched.
    #[inline]
    pub fn get_fetch_layout(&self, address: u16) -> LayoutHandle {
        let mut layouts = self.fetch_layouts.iter();
        let layout = layouts.find(|(other, _)| *other == address);
        layout.map_or(self.layout, |(_, layout)| *layout)
    }

    /// Set what devices can ever make visible.
    ///
    /// # Arguments
    /// * `mappings` - The mappings of all devices.
    pub(crate) fn set_possible_mappings(
        &mut self,
        mappings: impl IntoIterator<Item = Mapping>,
    ) {
        self.possible_mappings = mappings.into_iter().collect();
    }

    /// Set what programs find if they switch nothing.
    ///
    /// # Arguments
    /// * `mappings` - The mappings, in addition to the fixed ones.
    pub(crate) fn set_program_mappings(&mut self, mappings: Vec<Mapping>) {
        self.program_mappings = mappings;
    }

    /// Check whether the machine can switch memories.
    ///
    /// # Returns
    /// False if each memory has a fixed place. An address alone tells which
    /// one is meant then.
    pub fn has_banks(&self) -> bool {
        !self.possible_mappings.is_empty()
    }

    /// Get the layout that the CPU sees now.
    ///
    /// # Returns
    /// The layout.
    pub fn get_layout(&self) -> &MemoryLayout {
        self.get_earlier_layout(self.layout)
    }

    /// Get the handle of the layout that the CPU sees now.
    ///
    /// # Returns
    /// The handle. It stays valid when a device switches something.
    pub fn get_layout_handle(&self) -> LayoutHandle {
        self.layout
    }

    /// Get a layout that the CPU sees or has seen.
    ///
    /// # Arguments
    /// * `handle` - The handle that it had.
    ///
    /// # Returns
    /// The layout.
    pub fn get_earlier_layout(&self, handle: LayoutHandle) -> &MemoryLayout {
        &self.layouts[usize::from(handle.0)].1
    }

    /// Build the layout that programs find if they switch nothing.
    ///
    /// # Returns
    /// The layout.
    pub fn build_program_layout(&self) -> MemoryLayout {
        let mut mappings = self.fixed_mappings.clone();
        mappings.extend(&self.program_mappings);
        MemoryLayout::new(&mappings)
    }

    /// List where a memory can be, whether it is there now or not.
    ///
    /// # Arguments
    /// * `memory` - The memory.
    ///
    /// # Returns
    /// The parts.
    pub fn list_possible_mappings(&self, memory: MemoryHandle) -> Vec<Mapping> {
        let fixed_mappings = self.fixed_mappings.iter();
        let mappings = fixed_mappings.chain(&self.possible_mappings);
        let mappings = mappings.filter(|mapping| mapping.memory == memory);
        mappings.copied().collect()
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

    /// Change a byte of a memory, no matter whether the CPU sees it.
    ///
    /// # Arguments
    /// * `memory` - The memory. It can be a ROM.
    /// * `offset` - Place in the memory.
    /// * `value` - New value.
    pub(crate) fn change_byte(
        &mut self,
        memory: MemoryHandle,
        offset: usize,
        value: u8,
    ) {
        let entry = &self.entries[memory.0];
        self.bytes[entry.start..entry.start + entry.size][offset] = value;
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
        self.get_layout().find_byte(address)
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
        let mut mappings = self.get_layout().list_mappings();
        mappings.retain(|mapping| mapping.memory == memory);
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
