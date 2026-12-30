//! A minimal machine for testing the CPU and compiled programs.

use crate::target::Bus;

/// A flat memory is 64K of RAM without any other hardware.
///
/// Ports read as `FF` and ignore writes.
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
