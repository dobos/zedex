//! The connection between the CPU and the rest of the machine.

/// A bus carries every access the CPU makes to memory and ports.
///
/// Each function also lets the documented number of T-states pass. The CPU
/// itself keeps no time.
pub trait Bus {
    /// Read the first byte of an instruction. Takes 4 T-states.
    ///
    /// # Arguments
    /// * `address` - Address to read.
    ///
    /// # Returns
    /// The byte at the address.
    fn fetch_opcode(&mut self, address: u16) -> u8;

    /// Read one byte from memory. Takes 3 T-states.
    ///
    /// # Arguments
    /// * `address` - Address to read.
    ///
    /// # Returns
    /// The byte at the address.
    fn read_memory(&mut self, address: u16) -> u8;

    /// Write one byte to memory. Takes 3 T-states.
    ///
    /// # Arguments
    /// * `address` - Address to write.
    /// * `value` - Byte to store.
    fn write_memory(&mut self, address: u16, value: u8);

    /// Read one byte from a port. Takes 4 T-states.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    ///
    /// # Returns
    /// The byte the port supplies.
    fn read_port(&mut self, port: u16) -> u8;

    /// Write one byte to a port. Takes 4 T-states.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `value` - Byte to send.
    fn write_port(&mut self, port: u16, value: u8);

    /// Let time pass while the CPU works internally.
    ///
    /// # Arguments
    /// * `address` - Address the CPU leaves on the bus meanwhile.
    /// * `cycles` - Number of T-states.
    ///
    /// # Details
    /// The address matters on machines that slow the CPU down when it touches
    /// memory shared with the display.
    fn wait(&mut self, address: u16, cycles: u32);

    /// Check whether a device requests a maskable interrupt.
    ///
    /// # Returns
    /// True while the request is active.
    fn is_interrupt_requested(&self) -> bool {
        false
    }

    /// Accept a maskable interrupt. Takes 6 T-states.
    ///
    /// # Returns
    /// The data byte supplied by the interrupting device.
    fn acknowledge_interrupt(&mut self) -> u8 {
        0xFF
    }

    /// Take a pending non-maskable interrupt, if there is one.
    ///
    /// # Returns
    /// True if one was pending. It is no longer pending afterwards.
    fn take_nonmaskable_interrupt(&mut self) -> bool {
        false
    }
}
