//! The interface through which all hardware is plugged into a machine.

pub mod contention;
pub mod drive;
pub mod keyboard;
pub mod memory;
pub mod video;

use contention::DelayTable;
use keyboard::Key;
use video::Frame;

/// A memory range tells which addresses a device answers.
///
/// Ranges start and end on 256-byte boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryRange {
    /// First address.
    pub first: u16,
    /// Last address, included.
    pub last: u16,
    /// True if the device answers reads.
    pub is_readable: bool,
    /// True if the device answers writes.
    pub is_writable: bool,
    /// True if the CPU may have to wait, because a device uses this memory,
    /// too. How long, is in the delay table of that device.
    pub is_contended: bool,
}

/// An effect tells the machine whether a device changed its connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Nothing that concerns the machine.
    None,
    /// Memory ranges, interrupt requests or the next event may differ.
    Changed,
}

/// A device register is a named value shown by the debugger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRegister {
    /// Name, unique within the device.
    pub name: &'static str,
    /// Size in bits.
    pub bits: u8,
    /// Current value.
    pub value: u32,
}

/// A memory area is named memory inside a device, shown by the debugger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryArea<'a> {
    /// Name, unique within the device.
    pub name: &'a str,
    /// Current contents.
    pub bytes: &'a [u8],
}

/// A device is a piece of hardware connected to the bus of a machine.
///
/// Every function except `get_name` has a default, so that a device only
/// provides what it needs. All times are T-states since the machine started.
pub trait Device: Send {
    /// Get the name of the device.
    ///
    /// # Returns
    /// The name, unique within a machine.
    fn get_name(&self) -> &str;

    /// Return to the state after switching on.
    fn reset(&mut self) {}

    /// List the addresses the device answers at present.
    ///
    /// # Returns
    /// The ranges. A device added later covers those added before it.
    fn list_memory_ranges(&self) -> Vec<MemoryRange> {
        Vec::new()
    }

    /// Build the table with the delays of the CPU.
    ///
    /// # Returns
    /// The table, or nothing if the device never makes the CPU wait. The
    /// machine asks once, when the device is plugged in.
    fn build_delay_table(&self) -> Option<DelayTable> {
        None
    }

    /// Read a byte for the CPU.
    ///
    /// # Arguments
    /// * `address` - Address within a readable range.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// The byte.
    fn read_memory(&mut self, address: u16, clock: u64) -> u8 {
        let _ = clock;
        self.peek_memory(address)
    }

    /// Look at a byte without changing anything.
    ///
    /// # Arguments
    /// * `address` - Address within a readable range.
    ///
    /// # Returns
    /// The byte the CPU would read.
    fn peek_memory(&self, address: u16) -> u8 {
        let _ = address;
        0xFF
    }

    /// Change a byte from the debugger, even in ROM.
    ///
    /// # Arguments
    /// * `address` - Address within a readable range.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if the byte was changed.
    fn poke_memory(&mut self, address: u16, value: u8) -> bool {
        let _ = (address, value);
        false
    }

    /// Store a byte for the CPU.
    ///
    /// # Arguments
    /// * `address` - Address within a writable range.
    /// * `value` - Byte to store.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// Whether the connections of the device changed.
    fn write_memory(&mut self, address: u16, value: u8, clock: u64) -> Effect {
        let _ = (address, value, clock);
        Effect::None
    }

    /// Answer a port read.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// The byte, or nothing if the device does not use this port.
    fn read_port(&mut self, port: u16, clock: u64) -> Option<u8> {
        let _ = (port, clock);
        None
    }

    /// Receive a port write. Every device sees all writes.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `value` - Byte sent by the CPU.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// Whether the connections of the device changed.
    fn write_port(&mut self, port: u16, value: u8, clock: u64) -> Effect {
        let _ = (port, value, clock);
        Effect::None
    }

    /// Check whether the device wants to see instruction fetches.
    ///
    /// # Returns
    /// True to receive `begin_fetch` and `end_fetch`. Must never change.
    fn is_watching_fetches(&self) -> bool {
        false
    }

    /// Notice that the CPU is about to fetch an opcode.
    ///
    /// # Arguments
    /// * `address` - Address of the opcode.
    ///
    /// # Returns
    /// Whether the connections changed. If the device now covers the address,
    /// it supplies this opcode.
    fn begin_fetch(&mut self, address: u16) -> Effect {
        let _ = address;
        Effect::None
    }

    /// Notice that the CPU has fetched an opcode.
    ///
    /// # Arguments
    /// * `address` - Address of the opcode.
    ///
    /// # Returns
    /// Whether the connections changed. This affects the next access.
    fn end_fetch(&mut self, address: u16) -> Effect {
        let _ = address;
        Effect::None
    }

    /// Get the time at which the device next needs attention.
    ///
    /// # Returns
    /// The time, or nothing if the device is not waiting for any.
    fn get_next_event(&self) -> Option<u64> {
        None
    }

    /// Do the work that is due.
    ///
    /// # Arguments
    /// * `clock` - Current time, at or shortly after the requested time.
    ///
    /// # Returns
    /// Whether memory ranges changed. Interrupts and the next event are
    /// always checked afterwards.
    fn handle_event(&mut self, clock: u64) -> Effect {
        let _ = clock;
        Effect::None
    }

    /// Check whether the device requests a maskable interrupt.
    ///
    /// # Returns
    /// True for as long as the request lasts.
    fn is_requesting_interrupt(&self) -> bool {
        false
    }

    /// Notice that the CPU accepted the interrupt of this device.
    ///
    /// # Returns
    /// The data byte for the CPU. `FF` if the device supplies none.
    fn acknowledge_interrupt(&mut self) -> u8 {
        0xFF
    }

    /// Take a pending non-maskable interrupt, if there is one.
    ///
    /// # Returns
    /// True once for each interrupt.
    fn take_nonmaskable_interrupt(&mut self) -> bool {
        false
    }

    /// Get the last complete picture.
    ///
    /// # Returns
    /// The picture, or nothing if the device has no video output.
    fn get_frame(&self) -> Option<Frame> {
        None
    }

    /// Draw the picture as it is now, in the middle of a frame.
    ///
    /// # Returns
    /// The picture, or nothing if the device has no video output.
    fn draw_picture(&self) -> Option<Frame> {
        self.get_frame()
    }

    /// Get the number of frames completed.
    ///
    /// # Returns
    /// The number. It stays the same if the device has no video output.
    fn get_frame_count(&self) -> u64 {
        0
    }

    /// Check whether the device is a keyboard that knows a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    ///
    /// # Returns
    /// True if pressing the key has an effect.
    fn has_key(&self, key: Key) -> bool {
        let _ = key;
        false
    }

    /// Translate a character into the keys that enter it.
    ///
    /// # Arguments
    /// * `character` - The character.
    ///
    /// # Returns
    /// One list for each stroke, with the keys to hold together. Empty if
    /// the character cannot be entered.
    fn translate_character(&self, character: char) -> Vec<Vec<Key>> {
        let key = Key::Character(character);
        if self.has_key(key) {
            vec![vec![key]]
        } else {
            Vec::new()
        }
    }

    /// Notice that the user pressed a key and holds it.
    ///
    /// # Arguments
    /// * `key` - The key.
    fn press_key(&mut self, key: Key) {
        let _ = key;
    }

    /// Notice that the user released a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    fn release_key(&mut self, key: Key) {
        let _ = key;
    }

    /// Release all keys.
    fn release_all_keys(&mut self) {}

    /// List the registers for the debugger.
    ///
    /// # Returns
    /// The registers with their current values.
    fn list_registers(&self) -> Vec<DeviceRegister> {
        Vec::new()
    }

    /// Change a register from the debugger.
    ///
    /// # Arguments
    /// * `name` - Name of the register.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if the register exists and can be changed.
    fn set_register(&mut self, name: &str, value: u32) -> bool {
        let _ = (name, value);
        false
    }

    /// List the internal memory for the debugger.
    ///
    /// # Returns
    /// All memory of the device, also if the CPU cannot see it now.
    fn list_memory_areas(&self) -> Vec<MemoryArea<'_>> {
        Vec::new()
    }
}
