//! Plain ROM and RAM.

use std::error::Error;
use std::fmt;

use crate::device::{Device, Effect, MemoryArea, MemoryRange};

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

/// A memory block is a ROM or RAM at a fixed address.
pub struct MemoryBlock {
    name: String,
    range: MemoryRange,
    bytes: Vec<u8>,
}

impl MemoryBlock {
    /// Create a ROM.
    ///
    /// # Arguments
    /// * `name` - Name of the device.
    /// * `first` - Address of the first byte.
    /// * `bytes` - Contents.
    ///
    /// # Returns
    /// The new ROM.
    ///
    /// # Errors
    /// Fails if the size does not suit the address.
    pub fn create_rom(
        name: &str,
        first: u16,
        bytes: Vec<u8>,
    ) -> Result<Self, MemorySizeError> {
        Self::create_block(name, first, bytes, false)
    }

    /// Create a RAM filled with zeros.
    ///
    /// # Arguments
    /// * `name` - Name of the device.
    /// * `first` - Address of the first byte.
    /// * `size` - Size in bytes.
    ///
    /// # Returns
    /// The new RAM.
    ///
    /// # Errors
    /// Fails if the size does not suit the address.
    pub fn create_ram(
        name: &str,
        first: u16,
        size: usize,
    ) -> Result<Self, MemorySizeError> {
        Self::create_block(name, first, vec![0; size], true)
    }

    /// Create a ROM or RAM.
    ///
    /// # Arguments
    /// * `name` - Name of the device.
    /// * `first` - Address of the first byte.
    /// * `bytes` - Contents.
    /// * `is_writable` - True for RAM.
    ///
    /// # Returns
    /// The new block.
    ///
    /// # Errors
    /// Fails if the size does not suit the address.
    fn create_block(
        name: &str,
        first: u16,
        bytes: Vec<u8>,
        is_writable: bool,
    ) -> Result<Self, MemorySizeError> {
        let size = bytes.len();
        let start = usize::from(first);
        let is_aligned = (start | size).is_multiple_of(256);
        if size == 0 || !is_aligned || start + size > 0x10000 {
            return Err(MemorySizeError { size });
        }
        let range = MemoryRange {
            first,
            last: (start + size - 1) as u16,
            is_readable: true,
            is_writable,
        };
        Ok(Self {
            name: name.to_string(),
            range,
            bytes,
        })
    }
}

impl Device for MemoryBlock {
    fn get_name(&self) -> &str {
        &self.name
    }

    fn list_memory_ranges(&self) -> Vec<MemoryRange> {
        vec![self.range]
    }

    fn peek_memory(&self, address: u16) -> u8 {
        self.bytes[usize::from(address - self.range.first)]
    }

    fn poke_memory(&mut self, address: u16, value: u8) -> bool {
        self.bytes[usize::from(address - self.range.first)] = value;
        true
    }

    fn write_memory(&mut self, address: u16, value: u8, _clock: u64) -> Effect {
        self.poke_memory(address, value);
        Effect::None
    }

    fn list_memory_areas(&self) -> Vec<MemoryArea<'_>> {
        vec![MemoryArea {
            name: "contents",
            bytes: &self.bytes,
        }]
    }
}
